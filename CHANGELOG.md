# Changelog

All notable changes to this crate are documented here. The crate follows
[Semantic Versioning](https://semver.org/). The README carries the same entries.

## 0.3.0 - Unreleased

A rewrite on [windows-sys](https://crates.io/crates/windows-sys) 0.101 that covers the whole saved state API. Breaking: see [Migrating from 0.2](README.md#migrating-from-02).

- Fixed reading registers with current SDK versions of `vmsavedstatedumpprovider.dll`: `GetRegisterValue` got other parameters in the SDK for Windows 11, and the old bindings crashed with it.
- The DLL is loaded when it's first needed, from the program's folder, `PATH` or the newest Windows SDK, so that a program starts without it. DLLs of SDKs that are too old aren't used. `load_provider` picks one.
- Removed `build.rs`. The crate no longer needs a specific SDK version, or any, to build.
- Replaced `VmSavedStateDumpProvider` with `SavedState`, opened with `open_vmrs` or `open_bin_vsv` and released on drop, and its `Vp` values.
- Registers are typed: `X64Register` (also for x86 guests) and `Arm64Register`, read as a `RegisterValue` with integer, segment, descriptor table and FPU/SSE control accessors.
- Added reading of virtual memory (`read_virtual`), `translate`, which also tells how large an unmapped region is, and `windows_kernel`, which finds the kernel of a Windows guest.
- A read of physical memory ends at a gap. The DLL goes on with the memory behind the gap, which has other addresses.
- Added Virtual Trust Levels (`guest_enabled_vtls`, `enabled_vtls`, `active_vtl`, `is_active_vtl_enabled`, `force_active_vtl`), `guest_os`, nested virtualization (`is_nested_virtualization_enabled`, `is_nested_guest_mode`, `force_nested_host_mode`), `in_kernel_space`, `force_architecture`, `force_paging_mode`, `apply_memory_fix`, the memory block cache limit, and PE image scanning (`scan_for_dos_images`, `dos_images`).
- Added guest symbols: `SavedState::load_symbols` returns `Symbols`, with type sizes, fields, global variables, call stacks and a callback for debug messages.
- `locate_saved_state_files` returns `SavedStateFiles` with `PathBuf`s and takes an optional checkpoint name.
- Every error is a `winerror_rs::Error`; `ResultCode` and `VmSavedStateDumpResult` are gone.
- Edition 2024, MSRV 1.85. The crate builds on every target; the saved state API is Windows only. The test fixtures are no longer in the published package.

## 0.2.0 - Jul 25, 2019

- Updated the default Windows 10 SDK version to 10.0.18362.0. Its `vmsavedstatedumpprovider.dll` fixes loading several saved state files from one process, so the private DLL is no longer needed.

## 0.1.3 - Dec 20, 2018

- Cleaned up types and error handling.
- Internal refactoring and added type aliases for Windows types.
- Not recommended: the last version hardcoded to Windows 10 SDK 10.0.17763.0, whose `vmsavedstatedumpprovider.dll` is broken.

## 0.1.2 - Dec 20, 2018

- Completed the core implementation of the library.
- Added integration tests.
- Added a README note about the broken `vmsavedstatedumpprovider.dll` and a link to a private fix.
- Not recommended.

## 0.1.1 - Dec 14, 2018

- Minor bug fixes, still missing core functionality. Not recommended.

## 0.1.0 - Dec 14, 2018

- First release: basic bindings and Rust abstractions, with many bugs. Not recommended.
