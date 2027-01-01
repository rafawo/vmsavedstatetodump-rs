// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! Reads the saved state fixtures in this folder. They come from a 4-VP x86
//! virtual machine with 252 MiB of memory and no operating system installed.
//!
//! These tests need the Windows SDK, for its `vmsavedstatedumpprovider.dll`.
#![cfg(windows)]

use std::path::PathBuf;
use std::slice;

use vmsavedstatedump_rs::{
    Architecture, Arm64Register, GuestOs, PagingMode, SavedState, SavedStateFiles, Translation,
    X64Register, apply_pending_replay_log, codes,
};

/// The size of the guest's memory.
const SIZE: u64 = 252 * 1024 * 1024;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name)
}

fn vmrs() -> SavedState {
    SavedState::open_vmrs(fixture("test_file.VMRS")).expect("open the .vmrs fixture")
}

fn bin_vsv() -> SavedState {
    SavedStateFiles::BinVsv {
        bin: fixture("test_file.bin"),
        vsv: fixture("test_file.vsv"),
    }
    .open()
    .expect("open the .bin/.vsv fixture")
}

#[test]
fn missing_files_fail_with_file_not_found() {
    let error = SavedState::open_vmrs(fixture("missing.vmrs")).unwrap_err();
    assert_eq!(error.code(), codes::ERROR_FILE_NOT_FOUND, "{error:?}");
    let error =
        SavedState::open_bin_vsv(fixture("missing.bin"), fixture("missing.vsv")).unwrap_err();
    assert_eq!(error.code(), codes::ERROR_FILE_NOT_FOUND, "{error:?}");
}

#[test]
fn paths_with_nul_are_rejected() {
    let error = SavedState::open_vmrs("bad\0name.vmrs").unwrap_err();
    assert_eq!(error.code(), codes::E_INVALIDARG);
}

fn check_vps(state: &SavedState) {
    assert_eq!(state.vp_count().unwrap(), 4);
    let vps: Vec<_> = state.vps().unwrap().collect();
    assert_eq!(vps.len(), 4);
    for vp in vps {
        assert_eq!(vp.architecture().unwrap(), Architecture::X86);
        // The firmware runs without paging.
        assert_eq!(vp.paging_mode().unwrap(), PagingMode::NonPaged);
        // The fixture's boot processor has ECX = 4; the others are zero.
        let ecx = vp.register(X64Register::Rcx).unwrap().u32();
        assert_eq!(ecx, if vp.id() == 0 { 4 } else { 0 }, "VP {}", vp.id());
    }
}

#[test]
fn vmrs_virtual_processors() {
    check_vps(&vmrs());
}

#[test]
fn bin_vsv_virtual_processors() {
    check_vps(&bin_vsv());
}

#[test]
fn registers() {
    let state = vmrs();
    let vp = state.vp(0);
    for &register in X64Register::ALL {
        vp.register(register).unwrap();
    }
    let value = |register| vp.register(register).unwrap();
    assert_eq!(value(X64Register::Rip).u64(), 0x5ba9);
    assert_eq!(value(X64Register::Rflags).u32(), 0x1_0046);
    assert_eq!(value(X64Register::Dr7).u32(), 0x400);
    let cs = value(X64Register::Cs).segment();
    assert_eq!((cs.base, cs.limit), (0xf_0000, 0xffff));
    assert_eq!((cs.selector, cs.attributes), (0xf000, 0x9b));
    let gdtr = value(X64Register::Gdtr).table();
    assert_eq!((gdtr.base, gdtr.limit), (0xf_13f0, 0x20));
    let x87 = value(X64Register::FpControlStatus).fp_control_status();
    assert_eq!((x87.control, x87.status, x87.tag), (0x37f, 0, 0));
    let sse = value(X64Register::XmmControlStatus).xmm_control_status();
    assert_eq!(sse.status_control, 0x1f80);
    assert_eq!(sse.status_control_mask, 0xffff);

    let error = vp.register(Arm64Register::Pc).unwrap_err();
    assert_eq!(error.code(), codes::E_INVALIDARG, "{error:?}");
    let error = state.vp(4).register(X64Register::Rip).unwrap_err();
    assert_eq!(error.code(), codes::E_INVALIDARG, "{error:?}");
}

#[test]
fn memory_layout() {
    let state = vmrs();
    let ranges = state.memory_ranges().unwrap();
    assert_eq!(ranges, slice::from_ref(&(0..SIZE)));
    assert_eq!(state.raw_memory_size().unwrap(), SIZE);
    // With a single range from address 0, physical addresses and raw offsets match.
    for (address, offset) in [
        (0xC0FFE, Some(0xC0FFE)),
        (SIZE - 1, Some(SIZE - 1)),
        (SIZE, None),
        (u64::MAX, None),
    ] {
        assert_eq!(state.physical_to_raw_offset(address).unwrap(), offset);
    }
}

#[test]
fn raw_memory_reads_to_the_end() {
    let state = vmrs();
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut offset = 0u64;
    loop {
        let read = state.read_raw(offset, &mut buffer).unwrap();
        offset += read as u64;
        if read < buffer.len() {
            break;
        }
    }
    assert_eq!(offset, SIZE);
}

#[test]
fn physical_memory_reads() {
    let state = vmrs();
    let mut bytes = [0u8; 12];
    assert_eq!(state.read_physical(0xC0FFE, &mut bytes).unwrap(), 12);
    let words: Vec<u32> = bytes
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    assert_eq!(words, [75_826_887, 1_235_222_542, 3_439_375_364]);
    let mut raw = [0u8; 12];
    assert_eq!(state.read_raw(0xC0FFE, &mut raw).unwrap(), 12);
    assert_eq!(raw, bytes);

    // At the end of the memory, and past it.
    assert_eq!(state.read_physical(SIZE - 5, &mut bytes).unwrap(), 5);
    assert_eq!(state.read_physical(SIZE, &mut bytes).unwrap(), 0);
    assert_eq!(state.read_physical(0, &mut []).unwrap(), 0);
}

#[test]
fn without_paging_addresses_are_physical() {
    let state = vmrs();
    let vp = state.vp(0);
    assert_eq!(vp.virtual_to_physical(0xC0FFE).unwrap(), 0xC0FFE);
    assert_eq!(vp.translate(0).unwrap(), Translation::Mapped(0));
    let (mut bytes, mut same) = ([0u8; 5000], [0u8; 5000]);
    vp.read_virtual(0xC0FFE, &mut bytes).unwrap();
    assert_eq!(state.read_physical(0xC0FFE, &mut same).unwrap(), 5000);
    assert_eq!(bytes, same);
    let error = vp.read_virtual(SIZE - 5, &mut bytes).unwrap_err();
    assert_eq!(error.code(), codes::ERROR_HANDLE_EOF);

    // A mode that the caller picks counts for that processor only. There are no
    // page tables, so most addresses aren't mapped with it.
    vp.force_paging_mode(PagingMode::Long).unwrap();
    assert_eq!(vp.paging_mode().unwrap(), PagingMode::Long);
    assert_eq!(state.vp(1).paging_mode().unwrap(), PagingMode::NonPaged);
    vp.force_paging_mode(PagingMode::Bit32).unwrap();
    assert_eq!(vp.paging_mode().unwrap(), PagingMode::Bit32);
    vp.force_paging_mode(PagingMode::NonPaged).unwrap();
    assert_eq!(vp.virtual_to_physical(0xC0FFE).unwrap(), 0xC0FFE);
}

#[test]
fn memory_block_cache_limit_round_trips() {
    let state = vmrs();
    assert_eq!(state.memory_block_cache_limit().unwrap(), 0);
    state.set_memory_block_cache_limit(64).unwrap();
    assert_eq!(state.memory_block_cache_limit().unwrap(), 64);
}

#[test]
fn a_guest_without_an_operating_system() {
    let state = vmrs();
    assert_eq!(state.guest_os(0).unwrap(), GuestOs::Unknown);
    let error = state.guest_os(1).unwrap_err();
    assert_eq!(error.code(), codes::E_INVALIDARG);
    assert_eq!(state.guest_enabled_vtls().unwrap().bits(), 1);
    assert!(!state.is_nested_virtualization_enabled().unwrap());

    let vp = state.vp(0);
    assert!(vp.in_kernel_space().unwrap());
    assert!(!vp.is_nested_guest_mode().unwrap());
    vp.force_nested_host_mode(true).unwrap_err();
    assert_eq!(vp.windows_kernel().unwrap(), None);
    assert_eq!(vp.dos_images(0..0x10_0000).unwrap(), []);
}

#[test]
fn virtual_trust_levels() {
    let state = vmrs();
    let vp = state.vp(0);
    assert_eq!(vp.enabled_vtls().unwrap().bits(), 1);
    assert_eq!(vp.active_vtl().unwrap(), 0);
    assert!(vp.is_active_vtl_enabled().unwrap());

    // It's the active one all the same.
    let not_enabled = codes::VM_SAVED_STATE_DUMP_E_VP_VTL_NOT_ENABLED;
    let error = vp.force_active_vtl(1).unwrap_err();
    assert_eq!(error.code(), not_enabled, "{error:?}");
    assert!(!vp.is_active_vtl_enabled().unwrap());
    let error = vp.register(X64Register::Rip).unwrap_err();
    assert_eq!(error.code(), not_enabled, "{error:?}");
    vp.force_active_vtl(0).unwrap();
    assert_eq!(vp.register(X64Register::Rip).unwrap().u64(), 0x5ba9);
}

#[test]
fn forcing_an_architecture() {
    let state = vmrs();
    let vp = state.vp(1);
    vp.force_architecture(Architecture::Arm64).unwrap();
    assert_eq!(vp.architecture().unwrap(), Architecture::Arm64);
    assert_eq!(state.vp(0).architecture().unwrap(), Architecture::X86);
}

#[test]
fn replay_log_applies_to_a_copy() {
    // The API opens the file exclusively and rewrites it, so it gets a copy.
    // Nothing is pending in this file: how a pending log changes one isn't
    // tested.
    let copy = std::env::temp_dir().join(format!(
        "vmsavedstatedump-replay-{}.vmrs",
        std::process::id()
    ));
    std::fs::copy(fixture("test_file.VMRS"), &copy).unwrap();
    apply_pending_replay_log(&copy).unwrap();
    assert_eq!(SavedState::open_vmrs(&copy).unwrap().vp_count().unwrap(), 4);
    std::fs::remove_file(&copy).unwrap();
}
