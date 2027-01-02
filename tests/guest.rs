// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! Tests with the saved state of a running Windows guest. They are ignored by
//! default, because they need such a file, and Microsoft's symbol server for
//! the guest's kernel. To run them:
//!
//! ```text
//! set VMSAVEDSTATE_WINDOWS_GUEST=C:\path\to\vm.vmrs
//! cargo test --test guest -- --ignored
//! ```
//!
//! `guest/` next to this file has a program that makes one.
#![cfg(windows)]

use std::collections::BTreeSet;
use std::ops::{ControlFlow, Range};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use vmsavedstatedump_rs::{
    Architecture, DosImage, GuestOs, MicrosoftOs, Module, PagingMode, Result, SavedState, Symbols,
    Translation, Vp, X64Register, codes,
};

const PAGE: u64 = 4096;
const MIB: u64 = 1024 * 1024;

fn guest() -> SavedState {
    let path = std::env::var_os("VMSAVEDSTATE_WINDOWS_GUEST")
        .expect("set VMSAVEDSTATE_WINDOWS_GUEST to a .vmrs file of a running Windows guest");
    let state = SavedState::open_vmrs(path).expect("open the saved state");
    state.set_memory_block_cache_limit(256).unwrap();
    state
}

fn kernel(state: &SavedState) -> DosImage {
    state.vp(0).windows_kernel().unwrap().expect("a kernel")
}

/// For the tests that use symbols: a program can only have one `Symbols`.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// DbgHelp's option `SYMOPT_IGNORE_CVREC`.
const IGNORE_CVREC: u32 = 0x80;

#[link(name = "dbghelp", kind = "raw-dylib")]
unsafe extern "system" {
    safe fn SymGetOptions() -> u32;
    safe fn SymSetOptions(options: u32) -> u32;
}

/// Symbols with the kernel's as `nt`.
fn symbols<'a>(state: &'a SavedState, kernel: &DosImage) -> Symbols<'a> {
    let symbols = state.load_symbols(None).unwrap();
    symbols.load_module("ntkrnlmp.exe", "nt", kernel).unwrap();
    symbols
}

#[test]
#[ignore = "needs the saved state of a Windows guest"]
fn processors_and_memory() {
    let state = guest();
    let GuestOs::ClosedSource {
        os, major_version, ..
    } = state.guest_os(0).unwrap()
    else {
        panic!("not Windows: {:?}", state.guest_os(0));
    };
    assert_eq!((os, major_version), (MicrosoftOs::WindowsNt, 10));

    for vp in state.vps().unwrap() {
        assert_eq!(vp.architecture().unwrap(), Architecture::X64);
        assert_eq!(vp.paging_mode().unwrap(), PagingMode::Long);
        assert_eq!(vp.enabled_vtls().unwrap().iter().collect::<Vec<_>>(), [0]);
        // 256 handlers of 16 bytes.
        let handlers = vp.register(X64Register::Idtr).unwrap().table();
        assert_eq!(handlers.limit, 0xfff);

        // The same bytes at once, and page by page.
        let mut all = vec![0u8; 3 * 4096];
        let start = kernel(&state).base_address + 100;
        vp.read_virtual(start, &mut all).unwrap();
        for (n, part) in all.chunks(1000).enumerate() {
            let mut again = vec![0u8; part.len()];
            vp.read_virtual(start + 1000 * n as u64, &mut again)
                .unwrap();
            assert_eq!(again, part);
        }
        let error = vp.read_virtual(0, &mut all).unwrap_err();
        assert_eq!(error.code(), codes::VM_SAVED_STATE_DUMP_E_VA_NOT_MAPPED);
    }
}

#[test]
#[ignore = "needs the saved state of a Windows guest"]
fn memory_has_gaps() {
    let state = guest();
    let ranges = state.memory_ranges().unwrap();
    let total: u64 = ranges.iter().map(|range| range.end - range.start).sum();
    assert_eq!(total, state.raw_memory_size().unwrap());
    assert!(ranges.is_sorted_by(|a, b| a.end < b.start), "{ranges:x?}");
    let [first, second, ..] = ranges else {
        panic!("a guest with more memory has a gap: {ranges:x?}");
    };

    // A read ends at the gap.
    let mut bytes = [0u8; 2 * PAGE as usize];
    let mut read = |address| state.read_physical(address, &mut bytes).unwrap() as u64;
    assert_eq!(read(first.end - PAGE), PAGE);
    assert_eq!(read(first.end), 0);
    assert_eq!(read(second.start - 1), 0);
    assert_eq!(read(second.start), 2 * PAGE);
    // The file has none.
    let offset = |address| state.physical_to_raw_offset(address).unwrap();
    assert_eq!(offset(first.end - 1), Some(first.end - first.start - 1));
    assert_eq!(offset(first.end), None);
    assert_eq!(offset(second.start), Some(first.end - first.start));
    let mut raw = [0u8; 2 * PAGE as usize];
    state
        .read_raw(offset(second.start).unwrap(), &mut raw)
        .unwrap();
    assert_eq!(raw, bytes);
}

/// The pages of `range` that are mapped. Looks at the borders of each unmapped
/// region too.
fn mapped(vp: &Vp, range: Range<u64>) -> usize {
    let mut address = range.start;
    let mut pages = 0;
    while address < range.end {
        match vp.translate(address).unwrap() {
            Translation::Mapped(physical) => {
                assert_eq!(vp.virtual_to_physical(address).unwrap(), physical);
                pages += 1;
                address += PAGE;
            }
            unmapped @ Translation::Unmapped { size } => {
                let start = address - address % size;
                for other in [start, start + size - 1] {
                    assert_eq!(vp.translate(other).unwrap(), unmapped, "{address:#x}");
                }
                address = start + size;
            }
        }
    }
    pages
}

#[test]
#[ignore = "needs the saved state of a Windows guest"]
fn an_address_space_has_unmapped_regions() {
    let state = guest();
    let vp = state.vp(0);
    let kernel = kernel(&state);
    let image = kernel.base_address..kernel.base_address + u64::from(kernel.size);
    let pages = mapped(&vp, image);
    assert!(pages > 100, "{pages}");
    // The lower half of the addresses, in which there is a program or nothing.
    let pages = mapped(&vp, 0..1 << 47);
    println!("{pages} pages of a program");
}

#[test]
#[ignore = "needs the saved state of a Windows guest"]
fn memory_fixes_show_in_reads() {
    let state = guest();
    let vp = state.vp(0);
    let address = kernel(&state).base_address;
    let physical = vp.virtual_to_physical(address).unwrap();
    let mut fix = *b"fixed";
    vp.apply_memory_fix(address, &fix).unwrap();
    // The provider has a copy.
    fix.fill(0);
    std::hint::black_box(&mut fix);

    let mut bytes = [0u8; 5];
    vp.read_virtual(address, &mut bytes).unwrap();
    assert_eq!(&bytes, b"fixed");
    state.read_physical(physical, &mut bytes).unwrap();
    assert_eq!(&bytes, b"fixed");
    // It's in this saved state only, and not in the file.
    guest().read_physical(physical, &mut bytes).unwrap();
    assert_eq!(&bytes[..2], b"MZ");
}

#[test]
#[ignore = "needs the saved state of a Windows guest"]
fn images() {
    let state = guest();
    let vp = state.vp(0);
    let kernel = kernel(&state);
    assert_eq!(kernel.pdb_name, "ntkrnlmp");
    let base = kernel.base_address;
    let mut magic = [0u8; 2];
    vp.read_virtual(base, &mut magic).unwrap();
    assert_eq!(&magic, b"MZ");

    // More than one image is there, each of them once.
    let around = base - 64 * MIB..base + 64 * MIB;
    let images = vp.dos_images(around.clone()).unwrap();
    assert!(images.contains(&kernel), "{images:x?}");
    assert!(images.len() > 1, "{images:x?}");
    assert!(images.is_sorted_by(|a, b| a.base_address < b.base_address));

    let mut found = Vec::new();
    vp.scan_for_dos_images(around.clone(), &[], |image| {
        found.push(image.clone());
        ControlFlow::Break(())
    })
    .unwrap();
    assert_eq!(found.len(), 1);
    assert!(images.contains(&found[0]));

    // The range starts with its first address and ends before its last.
    for (range, count) in [(base..base, 0), (base..base + 1, 1), (base - 1..base, 0)] {
        assert_eq!(
            vp.dos_images(range.clone()).unwrap().len(),
            count,
            "{range:x?}"
        );
    }

    // Addresses on their own, one of which has no image.
    let addresses = [base, base + PAGE];
    found.clear();
    vp.scan_for_dos_images(0..0, &addresses, |image| {
        found.push(image.clone());
        ControlFlow::Continue(())
    })
    .unwrap();
    assert_eq!(found, [kernel]);

    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        vp.scan_for_dos_images(around, &[], |_| panic!("from the callback"))
    }));
    assert_eq!(
        *panic.unwrap_err().downcast::<&str>().unwrap(),
        "from the callback"
    );
}

#[test]
#[ignore = "needs the saved state of a Windows guest"]
fn types_and_variables() {
    let _one = one_at_a_time();
    let state = guest();
    let kernel = kernel(&state);
    let symbols = symbols(&state, &kernel);

    let list = "nt!_LIST_ENTRY";
    assert_eq!(symbols.type_size(0, list).unwrap(), Some(16));
    let fields = symbols.type_fields(0, list).unwrap().unwrap();
    let fields: Vec<_> = fields
        .iter()
        .map(|field| (field.name.as_str(), field.offset, field.size))
        .collect();
    assert_eq!(fields, [("Flink", 0, 8), ("Blink", 8, 8)]);
    assert_eq!(symbols.field_offset(0, list, "Blink").unwrap(), Some(8));
    assert_eq!(symbols.field_offset(0, list, "Nope").unwrap(), None);

    // Without the module, and one that isn't there.
    for name in ["_LIST_ENTRY", "nt!_NOT_A_TYPE"] {
        assert_eq!(symbols.type_size(0, name).unwrap(), None);
        assert_eq!(symbols.type_fields(0, name).unwrap(), None);
        assert_eq!(symbols.field_offset(0, name, "Flink").unwrap(), None);
    }

    let name = "nt!NtBuildNumber";
    let variable = symbols.global_variable(0, name).unwrap().unwrap();
    // Microsoft's public symbols don't have it.
    assert_eq!(variable.size, None);
    let mut build = [0u8; 4];
    symbols.read_global_variable(0, name, &mut build).unwrap();
    let mut again = [0u8; 4];
    state
        .vp(0)
        .read_virtual(variable.address, &mut again)
        .unwrap();
    assert_eq!(build, again);
    // The upper bits tell whether it's a debug build.
    assert_eq!(u32::from_le_bytes(build) as u16, 26100);

    let name = "nt!NotAVariable";
    assert_eq!(symbols.global_variable(0, name).unwrap(), None);
    let error = symbols.read_global_variable(0, name, &mut again);
    assert_eq!(error.unwrap_err().code(), codes::ERROR_NOT_FOUND);
}

#[test]
#[ignore = "needs the saved state of a Windows guest"]
fn call_stacks() {
    let _one = one_at_a_time();
    let state = guest();
    let kernel = kernel(&state);
    let vp = {
        let symbols = symbols(&state, &kernel);
        let stacks: Vec<_> = state
            .vps()
            .unwrap()
            .map(|vp| (vp.id(), symbols.unwind_call_stack(vp.id(), &[], 32)))
            .collect();
        // An idle processor, for one. Another can have been in a driver or a
        // program, whose symbols aren't here.
        let idle = |(vp, stack): &(u32, Result<String>)| {
            let stack = stack.as_ref().ok()?;
            stack.contains("ntkrnlmp!Ki").then(|| (*vp, stack.clone()))
        };
        let (vp, stack) = stacks
            .iter()
            .find_map(idle)
            .unwrap_or_else(|| panic!("{stacks:#?}"));
        let first = symbols.unwind_call_stack(vp, &[], 1).unwrap();
        assert_eq!(first.lines().count(), 2, "{first}");
        assert!(stack.starts_with(first.trim_end()), "{first} {stack}");
        vp
    };

    // With the modules given for the call, under a name of the caller's.
    let symbols = state.load_symbols(None).unwrap();
    symbols.unwind_call_stack(vp, &[], 32).unwrap_err();
    let modules = [Module {
        name: "windows.exe".to_owned(),
        image: kernel,
    }];
    let stack = symbols.unwind_call_stack(vp, &modules, 32).unwrap();
    assert!(stack.contains("windows!Ki"), "{stack}");
    let size = symbols.type_size(vp, "windows!_LIST_ENTRY").unwrap();
    assert_eq!(size, Some(16));
}

/// What an image's header says about its symbol file.
struct CodeView {
    /// The folder that symbol servers have the file in.
    id: String,
    /// Where the file's name is, which is the end of the record.
    name: u64,
    /// Where the record's size is.
    size: u64,
}

impl CodeView {
    /// The bytes of the record before the file's name.
    const HEADER: u32 = 24;

    fn of(vp: &Vp, image: &DosImage) -> Self {
        fn read<const N: usize>(vp: &Vp, address: u64) -> [u8; N] {
            let mut bytes = [0; N];
            vp.read_virtual(address, &mut bytes).unwrap();
            bytes
        }
        let number = |address| u64::from(u32::from_le_bytes(read(vp, address)));
        let base = image.base_address;
        // The seventh directory of a 64-bit image is the one for debuggers.
        let directory = base + number(base + 0x3c) + 24 + 112 + 6 * 8;
        let (entries, size) = (base + number(directory), number(directory + 4));
        let entry = (entries..entries + size)
            .step_by(28)
            .find(|entry| number(entry + 12) == 2)
            .expect("a CodeView record");
        let record = base + number(entry + 20);
        assert_eq!(&read::<4>(vp, record), b"RSDS");
        let [a, b, c, d, e, f, g, h, rest @ ..] = read::<16>(vp, record + 4);
        let mut id: String = [d, c, b, a, f, e, h, g]
            .iter()
            .chain(&rest)
            .map(|byte| format!("{byte:02X}"))
            .collect();
        id += &format!("{:X}", number(record + 20));
        Self {
            id,
            name: record + u64::from(Self::HEADER),
            size: entry + 16,
        }
    }
}

/// An image names its symbol file by a path, and the guest can put any there.
#[test]
#[ignore = "needs the saved state of a Windows guest"]
fn a_guest_does_not_choose_files_of_the_host() {
    let _one = one_at_a_time();
    let state = guest();
    let vp = state.vp(0);
    let kernel = kernel(&state);
    drop(symbols(&state, &kernel));

    // The kernel's symbols in another place, and under another name.
    let record = CodeView::of(&vp, &kernel);
    let program = std::env::current_exe().unwrap();
    let folder = program.with_file_name("sym").join("ntkrnlmp.pdb");
    let file = program.with_file_name("chosen-by-the-guest.pdb");
    std::fs::copy(folder.join(&record.id).join("ntkrnlmp.pdb"), &file).unwrap();
    let name = format!("{}\0", file.to_str().unwrap());
    let size = CodeView::HEADER + name.len() as u32;
    vp.apply_memory_fix(record.name, name.as_bytes()).unwrap();
    vp.apply_memory_fix(record.size, &size.to_le_bytes())
        .unwrap();

    // DbgHelp would take them.
    for (ignored, size) in [(true, None), (false, Some(16))] {
        let symbols = state.load_symbols(None).unwrap();
        if !ignored {
            symbols
                .with_dbghelp(|_| SymSetOptions(SymGetOptions() & !IGNORE_CVREC))
                .unwrap();
        }
        symbols.load_module("ntkrnlmp.exe", "nt", &kernel).unwrap();
        assert_eq!(symbols.type_size(0, "nt!_LIST_ENTRY").unwrap(), size);
        // What the image exports is there without symbols.
        let export = symbols.global_variable(0, "nt!NtBuildNumber").unwrap();
        assert!(export.is_some());
    }
    std::fs::remove_file(file).unwrap();
}

#[test]
#[ignore = "needs the saved state of a Windows guest"]
fn one_saved_state_has_symbols() {
    let _one = one_at_a_time();
    let (state, other) = (guest(), guest());
    let kernel = kernel(&state);
    let size = |symbols: &Symbols| symbols.type_size(0, "nt!_LIST_ENTRY").unwrap();

    let first = state.load_symbols(None).unwrap();
    let messages = Arc::new(AtomicUsize::new(0));
    first
        .set_debug_callback({
            let messages = messages.clone();
            move |message| {
                println!("{}", message.trim_end());
                messages.fetch_add(1, Ordering::Relaxed);
            }
        })
        .unwrap();
    first.load_module("ntkrnlmp.exe", "nt", &kernel).unwrap();
    assert_ne!(messages.load(Ordering::Relaxed), 0);
    assert!(!first.with_dbghelp(|handle| handle.is_null()).unwrap());
    assert_eq!(size(&first), Some(16));

    for state in [&state, &other] {
        let error = state.load_symbols(None).unwrap_err();
        assert_eq!(error.code(), codes::ERROR_BUSY, "{error:?}");
    }
    // An image keeps its first name.
    first.load_module("ntkrnlmp.exe", "other", &kernel).unwrap();
    assert_eq!(first.type_size(0, "other!_LIST_ENTRY").unwrap(), None);

    // The next ones start without modules, and without the callback.
    drop(first);
    assert_eq!(Arc::strong_count(&messages), 1);
    let second = other.load_symbols(None).unwrap();
    assert_eq!(size(&second), None);
    second
        .load_module_with_file("ntkrnlmp.exe", "nt", &kernel)
        .unwrap();
    assert_eq!(size(&second), Some(16));

    // Symbols that are leaked go with their saved state.
    std::mem::forget(second);
    state.load_symbols(None).unwrap_err();
    drop(other);
    assert_eq!(size(&symbols(&state, &kernel)), Some(16));
}

/// The threads that the scan calls from, for the documentation of it.
#[test]
#[ignore = "needs the saved state of a Windows guest"]
fn a_scan_has_threads_of_its_own() {
    let state = guest();
    let base = kernel(&state).base_address;
    let mut threads = BTreeSet::new();
    let caller = format!("{:?}", std::thread::current().id());
    let range = base - 512 * MIB..base + 512 * MIB;
    state
        .vp(0)
        .scan_for_dos_images(range, &[], |_| {
            threads.insert(format!("{:?}", std::thread::current().id()));
            ControlFlow::Continue(())
        })
        .unwrap();
    println!("called from {caller}, which called {threads:?}");
}
