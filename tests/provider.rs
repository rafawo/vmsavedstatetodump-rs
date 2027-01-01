// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! Picking the provider's DLL. These tests have a program of their own, because
//! a program uses only one.
#![cfg(windows)]

use std::path::{Path, PathBuf};

use vmsavedstatedump_rs::{HResult, Result, SavedState, codes};

fn load_provider(dll: impl AsRef<Path>) -> Result<()> {
    // SAFETY: the DLLs are Microsoft's.
    unsafe { vmsavedstatedump_rs::load_provider(dll) }
}

/// The DLL of a Windows SDK in its usual place.
fn sdk_dll() -> PathBuf {
    let kits = std::env::var_os("ProgramFiles(x86)").expect("a 64-bit Windows");
    let kits = Path::new(&kits).join(r"Windows Kits\10\bin");
    let folder = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    std::fs::read_dir(kits)
        .expect("a Windows SDK")
        .map(|version| version.unwrap().path().join(folder))
        .map(|folder| folder.join("vmsavedstatedumpprovider.dll"))
        .filter(|dll| dll.is_file())
        .max()
        .expect("a Windows SDK with the DLL")
}

#[test]
fn a_program_picks_the_dll_once() {
    const ERROR_MOD_NOT_FOUND: HResult = HResult::from_win32(126);
    const ERROR_PROC_NOT_FOUND: HResult = HResult::from_win32(127);
    const ERROR_ALREADY_INITIALIZED: HResult = HResult::from_win32(1247);

    // One that isn't there and one that isn't the right one don't count.
    let error = load_provider(r"C:\missing\vmsavedstatedumpprovider.dll").unwrap_err();
    assert_eq!(error.code(), ERROR_MOD_NOT_FOUND, "{error:?}");
    let error = load_provider(r"C:\Windows\System32\kernel32.dll").unwrap_err();
    assert_eq!(error.code(), ERROR_PROC_NOT_FOUND, "{error:?}");
    let error = load_provider("vmsavedstatedumpprovider.dll").unwrap_err();
    assert_eq!(error.code(), codes::E_INVALIDARG, "{error:?}");

    let folder = std::env::temp_dir().join(format!("vmsavedstatedump-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let copy = folder.join("copy-of-the-provider.dll");
    std::fs::copy(sdk_dll(), &copy).unwrap();
    load_provider(&copy).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/test_file.VMRS");
    let state = SavedState::open_vmrs(fixture).unwrap();
    assert_eq!(state.vp_count().unwrap(), 4);

    let error = load_provider(&copy).unwrap_err();
    assert_eq!(error.code(), ERROR_ALREADY_INITIALIZED, "{error:?}");
    // Windows doesn't delete the file of a loaded DLL.
    std::fs::remove_file(&copy).unwrap_err();
}
