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
//! These tests need `vmsavedstatedumpprovider.dll` from the Windows SDK on
//! `PATH`.
#![cfg(windows)]

use std::ops::ControlFlow;
use std::path::PathBuf;

use vmsavedstatedump_rs::{
    Architecture, MemoryChunk, PagingMode, SavedState, SavedStateFiles, X64Register,
    apply_pending_replay_log,
};
use winerror_rs::codes;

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
        assert_eq!(vp.paging_mode().unwrap(), PagingMode::Bit32);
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
fn every_register_can_be_read() {
    let state = vmrs();
    let vp = state.vp(0);
    for register in X64Register::ALL {
        let value = vp.register(register);
        println!("{register:?} = {value:?}");
    }
    let cs = vp.register(X64Register::Cs).unwrap().segment();
    println!("CS = {cs:?}");
    let gdtr = vp.register(X64Register::Gdtr).unwrap().table();
    println!("GDTR = {gdtr:?}");
}

#[test]
fn memory_layout() {
    let state = vmrs();
    let chunks = state.memory_chunks().unwrap();
    assert_eq!(chunks.page_size(), 4096);
    assert_eq!(
        chunks.as_slice(),
        [MemoryChunk {
            start_page: 0,
            page_count: 64512
        }]
    );
    assert_eq!(chunks.total_size(), 264_241_152);
    assert_eq!(state.raw_memory_size().unwrap(), 264_241_152);
    // With a single chunk from address 0, physical addresses and raw offsets match.
    assert_eq!(state.physical_to_raw_offset(0xC0FFE).unwrap(), 0xC0FFE);
}

#[test]
fn raw_memory_reads_to_the_end() {
    let state = vmrs();
    let size = state.raw_memory_size().unwrap();
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut offset = 0u64;
    loop {
        let read = state.read_raw(offset, &mut buffer).unwrap();
        offset += read as u64;
        if read < buffer.len() {
            break;
        }
    }
    assert_eq!(offset, size);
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
}

#[test]
fn address_translation_needs_page_tables() {
    // No guest ever ran, so there are no page tables to translate through.
    let error = vmrs().vp(0).virtual_to_physical(0xC0FFE).unwrap_err();
    println!("{error}");
}

#[test]
fn memory_block_cache_limit_round_trips() {
    let state = vmrs();
    let limit = state.memory_block_cache_limit().unwrap();
    println!("cache limit {limit}");
    state
        .set_memory_block_cache_limit(64 * 1024 * 1024)
        .unwrap();
    assert_eq!(state.memory_block_cache_limit().unwrap(), 64 * 1024 * 1024);
}

#[test]
fn guest_state_queries() {
    // The fixture has no guest OS, so most of these report empty values or
    // errors; the test shows that every call returns instead of crashing.
    let state = vmrs();
    println!("guest VTLs: {:?}", state.guest_enabled_vtls());
    println!("guest OS: {:?}", state.guest_os(0));
    println!(
        "nested virtualization: {:?}",
        state.is_nested_virtualization_enabled()
    );
    let vp = state.vp(0);
    println!("in kernel space: {:?}", vp.in_kernel_space());
    println!("enabled VTLs: {:?}", vp.enabled_vtls());
    println!("active VTL: {:?}", vp.active_vtl());
    println!("active VTL enabled: {:?}", vp.is_active_vtl_enabled());
    println!("nested host mode: {:?}", vp.is_nested_host_mode());
    let mut found = 0;
    let scan = vp.scan_for_dos_images(0..0x10_0000, &[], |image| {
        println!("found {image:?}");
        found += 1;
        ControlFlow::Continue(())
    });
    println!("DOS image scan: {scan:?}, {found} found");
}

#[test]
fn forcing_architecture_and_paging_mode() {
    let state = vmrs();
    let vp = state.vp(1);
    vp.force_paging_mode(PagingMode::NonPaged).unwrap();
    // Without paging, a virtual address is its physical address.
    println!("{:?}", vp.virtual_to_physical(0x1000));
    vp.force_architecture(Architecture::X86).unwrap();
    assert_eq!(vp.architecture().unwrap(), Architecture::X86);
}

#[test]
fn replay_log_applies_to_a_copy() {
    // The API opens the file exclusively and rewrites it, so it gets a copy of
    // its own fixture.
    let copy = std::env::temp_dir().join(format!(
        "vmsavedstatedump-replay-{}.vmrs",
        std::process::id()
    ));
    std::fs::copy(fixture("test_file.apply_pending_replay_log.VMRS"), &copy).unwrap();
    apply_pending_replay_log(&copy).unwrap();
    assert_eq!(SavedState::open_vmrs(&copy).unwrap().vp_count().unwrap(), 4);
    std::fs::remove_file(&copy).unwrap();
}
