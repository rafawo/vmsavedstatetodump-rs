# vmsavedstatedump_rs

[![crates.io](https://img.shields.io/crates/v/vmsavedstatedump_rs.svg)](https://crates.io/crates/vmsavedstatedump_rs)
[![docs.rs](https://docs.rs/vmsavedstatedump_rs/badge.svg)](https://docs.rs/vmsavedstatedump_rs)
[![CI](https://github.com/rafawo/vmsavedstatetodump-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/rafawo/vmsavedstatetodump-rs/actions/workflows/ci.yml)

Safe, idiomatic Rust access to Hyper-V saved state files.

When Hyper-V saves or checkpoints a virtual machine, it writes the guest's memory and processor state to a `.vmrs` file (or, before Windows 10 version 1607, a `.bin` and a `.vsv` file). This crate reads those files through the [VM Saved State Dump Provider](https://learn.microsoft.com/virtualization/api/vm-dump-provider/vm-dump-provider) API: virtual processor registers, paging mode, address translation, guest physical memory, guest OS details, Virtual Trust Levels and, with symbols loaded, global variables, type layouts and call stacks. That is enough to inspect a guest the way a debugger would, without the guest running.

```rust
use vmsavedstatedump_rs::{SavedState, X64Register};

let state = SavedState::open_vmrs(r"C:\VMs\test\Virtual Machines\vm.vmrs")?;
for vp in state.vps()? {
    let rip = vp.register(X64Register::Rip)?.u64();
    println!("VP {}: {:?}, {:?}, RIP {rip:#x}", vp.id(), vp.architecture()?, vp.paging_mode()?);
}

// Translate a guest virtual address and read what it points to.
let vp = state.vp(0);
let physical = vp.virtual_to_physical(0xFFFF_F800_0000_0000)?;
let mut bytes = [0u8; 64];
state.read_physical(physical, &mut bytes)?;

// With kernel symbols loaded, look up types and globals by name.
let symbols = state.load_symbols(None, false)?;
let size = symbols.type_size(0, "nt!_EPROCESS")?;
let build = symbols.global_variable(0, "nt!NtBuildNumber")?;
println!("{}", symbols.unwind_call_stack(0, &[], 32)?);
```

## Requirements

The API lives in `vmsavedstatedumpprovider.dll`, which ships with the [Windows SDK](https://developer.microsoft.com/windows/downloads/windows-sdk/) (in `Windows Kits\10\bin\<version>\x64`), not with Windows. Building needs nothing beyond Rust: the import comes from [windows-sys](https://crates.io/crates/windows-sys), with no SDK, import library or build script. Running needs the DLL next to the executable or on `PATH`, or Windows refuses to start the program.

The crate builds on every target, so code using it can be checked on any OS. The register and data types are portable; reading a saved state is Windows only.

## API

| Item | What it does |
| --- | --- |
| `SavedState` | An open saved state, released on drop: memory layout, physical and raw memory reads, guest VTLs, guest OS, nested virtualization, cache limit |
| `Vp` | A virtual processor: architecture, paging mode, registers, address translation, VTL state, nested host mode, forcing helpers, memory fixes, PE image scan |
| `Symbols` | Loaded guest symbols, unloaded on drop: module symbols, type sizes and fields, global variables, call stack unwinding |
| `X64Register`, `Arm64Register`, `RegisterValue` | Typed register names and values |
| `locate_saved_state_files`, `SavedStateFiles` | Find a virtual machine's saved state files through Hyper-V |
| `apply_pending_replay_log` | Write a `.vmrs` file's pending replay log into the file |

Every error is a [`winerror_rs::Error`](https://docs.rs/winerror-rs), which carries the `HRESULT` and its system message. The saved state specific codes, such as `VM_SAVED_STATE_DUMP_E_VA_NOT_MAPPED`, are in `winerror_rs::codes`.

## Design

- The public API takes and returns Rust types only. windows-sys is an internal detail, and CI checks that none of its types appear in the documentation.
- Handles close themselves: `SavedState` and `Symbols` release on drop, and `Symbols` borrows the `SavedState` it came from.
- `SavedState` is `Send` but not `Sync`: the provider keeps per-handle caches.
- Callbacks into Rust (`scan_for_dos_images`, `set_debug_callback`) catch panics instead of unwinding into the DLL.

## Migrating from 0.2

| 0.2 | 0.3 |
| --- | --- |
| `vmsavedstatedump::VmSavedStateDumpProvider` | `SavedState` |
| `VmSavedStateDumpProvider::load_vmrs(&str)` | `SavedState::open_vmrs(impl AsRef<Path>)` |
| `VmSavedStateDumpProvider::load_bin_vsv(&str, &str)` | `SavedState::open_bin_vsv(bin, vsv)` |
| `vp_iter()`, `VirtualProcessor` | `vps()?`, `vp(id)`, `Vp` |
| `get_vp_architecture(id)` | `vp(id).architecture()` |
| `get_vp_paging_mode(id)` | `vp(id).paging_mode()` |
| `get_vp_register_value(id, arch, RegisterRawId { register_id_x86: RegisterIdx86::Ecx })` | `vp(id).register(X64Register::Rcx)?.u32()` |
| `read_guest_physical_address(gpa, buf) -> u32` | `read_physical(gpa, buf) -> usize` |
| `guest_virtual_to_physical_address(id, gva)` | `vp(id).virtual_to_physical(gva)` |
| `guest_physical_memory_chunks() -> (u64, Vec<GpaMemoryChunk>)` | `memory_chunks()`, with `page_size()` and an iterator of `MemoryChunk` |
| `guest_physical_address_to_raw_saved_memory_offset(gpa)` | `physical_to_raw_offset(gpa)` |
| `read_guest_raw_saved_memory(offset, buf)` | `read_raw(offset, buf)` |
| `guest_raw_saved_memory_size()` | `raw_memory_size()` |
| `locate_saved_state_files(vm, snapshot) -> VmSavedStateFile` | `locate_saved_state_files(vm, Option<&str>) -> SavedStateFiles` |
| `apply_pending_replay_log(&str)` | `apply_pending_replay_log(impl AsRef<Path>)` |
| `ResultCode`, `VmSavedStateDumpResult<T>` | `winerror_rs::Error`, `winerror_rs::Result<T>` |
| `WIN10SDK_PATH`, `WIN10SDK_VERSION` and the copied DLL | Gone: put the SDK's DLL on `PATH` |

Registers moved to one numbering: x86 guests use the `X64Register` names, and `X64Register::Rcx` reads `ECX` in its low 32 bits.

## Development

```text
git clone https://github.com/rafawo/vmsavedstatetodump-rs.git
cd vmsavedstatetodump-rs
cargo test
```

On Windows the tests read the saved state fixtures in `tests/` and need the SDK's `vmsavedstatedumpprovider.dll` on `PATH`, for example:

```text
set PATH=C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64;%PATH%
```

The symbol tests in `tests/symbols.rs` need a saved state of a running Windows guest and a symbol server, so they are ignored by default. That file explains how to run them.

## Changelog

The same entries are in [CHANGELOG.md](CHANGELOG.md).

### 0.3.0 - Unreleased

A rewrite on [windows-sys](https://crates.io/crates/windows-sys) 0.101 that covers the whole saved state API. Breaking: see [Migrating from 0.2](#migrating-from-02).

- Fixed reading registers against current SDK versions of `vmsavedstatedumpprovider.dll`: the old bindings used the pre-2020 `GetRegisterValue` signature and crashed.
- Removed `build.rs`. The crate no longer needs a specific SDK version to build; the DLL is found at run time.
- Replaced `VmSavedStateDumpProvider` with `SavedState`, opened with `open_vmrs` or `open_bin_vsv` and released on drop, and its `Vp` values.
- Registers are typed: `X64Register` (also for x86 guests) and `Arm64Register`, read as a `RegisterValue` with integer, segment, descriptor table and FPU/SSE control accessors.
- Added Virtual Trust Levels (`guest_enabled_vtls`, `enabled_vtls`, `active_vtl`, `is_active_vtl_enabled`, `force_active_vtl`), `guest_os`, nested virtualization (`is_nested_virtualization_enabled`, `is_nested_host_mode`, `force_nested_host_mode`), `in_kernel_space`, `force_architecture`, `force_paging_mode`, `apply_memory_fix`, the memory block cache limit, and PE image scanning (`scan_for_dos_images`, `dos_images`).
- Added the symbol provider: `SavedState::load_symbols` returns `Symbols`, with module symbol loading, type sizes, field offsets and layouts, global variables, call stack unwinding and a debug message callback.
- `locate_saved_state_files` returns `SavedStateFiles` with `PathBuf`s and takes an optional checkpoint name.
- Every error is a `winerror_rs::Error`; `ResultCode` and `VmSavedStateDumpResult` are gone.
- Edition 2024, MSRV 1.85. The crate builds on every target; the saved state API is Windows only. The test fixtures are no longer in the published package.

### 0.2.0 - Jul 25, 2019

- Updated the default Windows 10 SDK version to 10.0.18362.0. Its `vmsavedstatedumpprovider.dll` fixes loading several saved state files from one process, so the private DLL is no longer needed.

### 0.1.3 - Dec 20, 2018

- Cleaned up types and error handling.
- Internal refactoring and added type aliases for Windows types.
- Not recommended: the last version hardcoded to Windows 10 SDK 10.0.17763.0, whose `vmsavedstatedumpprovider.dll` is broken.

### 0.1.2 - Dec 20, 2018

- Completed the core implementation of the library.
- Added integration tests.
- Added a README note about the broken `vmsavedstatedumpprovider.dll` and a link to a private fix.
- Not recommended.

### 0.1.1 - Dec 14, 2018

- Minor bug fixes, still missing core functionality. Not recommended.

### 0.1.0 - Dec 14, 2018

- First release: basic bindings and Rust abstractions, with many bugs. Not recommended.

## Minimum supported Rust version

1.85.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
