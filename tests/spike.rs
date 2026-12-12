//! Step 1 spike: read the existing fixture through windows-sys.
#![cfg(windows)]

use std::path::PathBuf;
use vmsavedstatedump_rs::spike::SavedState;
use windows_sys::Win32::System::Hypervisor::{Arch_x86, X64_RegisterRcx};
use winerror_rs::codes;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("test_file.VMRS")
}

#[test]
fn reads_vp_count_architecture_and_register() {
    let state = SavedState::load_vmrs(&fixture()).expect("load");
    assert_eq!(state.vp_count().expect("vp count"), 4);
    assert_eq!(state.architecture(0).expect("arch"), Arch_x86);
    // The old API's x86 ECX was index 1, the same index as X64_RegisterRcx in
    // the unified REGISTER_ID enumeration.
    let ecx = state.register(0, X64_RegisterRcx).expect("register");
    println!("ECX = {ecx}");
    assert_eq!(ecx, 4);
}

#[test]
fn missing_file_maps_to_a_named_code() {
    let err = SavedState::load_vmrs(&fixture().with_file_name("missing.vmrs"))
        .err()
        .expect("must fail");
    println!("{err}");
    assert_eq!(err.code(), codes::ERROR_FILE_NOT_FOUND, "{:?}", err);
}
