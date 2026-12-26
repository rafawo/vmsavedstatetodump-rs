// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! Symbol and call stack tests. They need a saved state of a running Windows
//! guest and access to a symbol server, which CI doesn't have, so they are
//! ignored by default. To run them:
//!
//! ```text
//! set VMSAVEDSTATE_WINDOWS_GUEST=C:\path\to\vm.vmrs
//! cargo test --test symbols -- --ignored --nocapture
//! ```
//!
//! `_NT_SYMBOL_PATH` picks the symbol server; the provider's default is used
//! without it.
#![cfg(windows)]

use vmsavedstatedump_rs::{GuestOs, MicrosoftOs, SavedState};

fn windows_guest() -> SavedState {
    let path = std::env::var_os("VMSAVEDSTATE_WINDOWS_GUEST")
        .expect("set VMSAVEDSTATE_WINDOWS_GUEST to a .vmrs file of a running Windows guest");
    SavedState::open_vmrs(path).expect("open the saved state")
}

#[test]
#[ignore = "needs a Windows guest saved state and a symbol server"]
fn guest_details() {
    let state = windows_guest();
    let os = state.guest_os(0).unwrap();
    println!("{os:?}");
    assert!(matches!(
        os,
        GuestOs::ClosedSource {
            os: MicrosoftOs::WindowsNt,
            ..
        }
    ));
    let vp = state.vp(0);
    println!(
        "kernel images: {:?}",
        vp.dos_images(0xFFFF_F800_0000_0000..0xFFFF_F810_0000_0000)
    );
}

#[test]
#[ignore = "needs a Windows guest saved state and a symbol server"]
fn kernel_symbols() {
    let state = windows_guest();
    let symbols = state.load_symbols(None, false).unwrap();
    symbols
        .set_debug_callback(Some(|message| println!("[provider] {message}")))
        .unwrap();

    let size = symbols.type_size(0, "nt!_EPROCESS").unwrap();
    println!("_EPROCESS is {size} bytes");
    assert!(size > 0);
    let offset = symbols
        .field_offset(0, "nt!_EPROCESS", "UniqueProcessId")
        .unwrap();
    println!("UniqueProcessId at {offset:?}");
    assert!(offset.is_some());
    assert_eq!(
        symbols
            .field_offset(0, "nt!_EPROCESS", "NoSuchField")
            .unwrap(),
        None
    );
    println!("{}", symbols.type_fields(0, "nt!_LIST_ENTRY").unwrap());

    let build = symbols.global_variable(0, "nt!NtBuildNumber").unwrap();
    let mut bytes = vec![0u8; build.size as usize];
    symbols
        .read_global_variable(0, "nt!NtBuildNumber", &mut bytes)
        .unwrap();
    println!("NtBuildNumber at {:#x}: {bytes:02x?}", build.address);

    println!("{}", symbols.unwind_call_stack(0, &[], 32).unwrap());
    symbols.set_debug_callback(None).unwrap();
}
