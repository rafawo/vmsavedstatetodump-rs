# vmsavedstatedump_rs

[![crates.io](https://img.shields.io/crates/v/vmsavedstatedump_rs.svg)](https://crates.io/crates/vmsavedstatedump_rs)
[![docs.rs](https://docs.rs/vmsavedstatedump_rs/badge.svg)](https://docs.rs/vmsavedstatedump_rs)
[![CI](https://github.com/rafawo/vmsavedstatetodump-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/rafawo/vmsavedstatetodump-rs/actions/workflows/ci.yml)

Safe, idiomatic Rust access to Hyper-V saved state files.

When Hyper-V saves or checkpoints a virtual machine, it writes the guest's memory and processor state to a `.vmrs` file (or a `.bin` and a `.vsv` file, for virtual machines that still have the configuration version of Windows Server 2012 R2 or an older one). This crate reads those files through the [VM Saved State Dump Provider](https://learn.microsoft.com/virtualization/api/vm-dump-provider/vm-dump-provider) API: virtual processor registers, paging mode, address translation, guest memory, guest OS details, Virtual Trust Levels and, with symbols loaded, global variables, type layouts and call stacks. That is enough to inspect a guest the way a debugger would, without the guest running.

```rust
use vmsavedstatedump_rs::{SavedState, X64Register};

let state = SavedState::open_vmrs(r"C:\VMs\test\Virtual Machines\vm.vmrs")?;
for vp in state.vps()? {
    let rip = vp.register(X64Register::Rip)?.u64();
    println!("VP {}: {:?}, {:?}, RIP {rip:#x}", vp.id(), vp.architecture()?, vp.paging_mode()?);
}

// Find the Windows kernel, and read its first bytes.
let vp = state.vp(0);
let kernel = vp.windows_kernel()?.expect("a Windows guest");
let mut bytes = [0u8; 64];
vp.read_virtual(kernel.base_address, &mut bytes)?;

// With the kernel's symbols, look up types and variables by name.
let symbols = state.load_symbols(None)?;
symbols.load_module("ntkrnlmp.exe", "nt", &kernel)?;
let size = symbols.type_size(0, "nt!_EPROCESS")?;
let processes = symbols.global_variable(0, "nt!PsActiveProcessHead")?;
println!("{}", symbols.unwind_call_stack(0, &[], 32)?);
```

[`examples/processes.rs`](examples/processes.rs) goes on from there and lists the guest's processes.

## Requirements

The API is in `vmsavedstatedumpprovider.dll`, which comes with the [Windows SDK](https://developer.microsoft.com/windows/downloads/windows-sdk/) (in `Windows Kits\10\bin\<version>\x64`), not with Windows. It must be from the SDK for Windows 11, 10.0.22000, or a newer one. The crate loads it when it first needs it: from the folder of the program or one on `PATH`, or else from the newest SDK on the computer. `load_provider` picks another one. A program without the DLL starts, and gets an error from the first function that needs it.

Building needs nothing beyond Rust, on any OS. The register and data types are portable, and reading a saved state is Windows only.

Symbols come from Microsoft's symbol server or wherever `load_symbols` is told to look. Its documentation says what that needs.

## API

| Item | What it does |
| --- | --- |
| `SavedState` | An open saved state, released on drop: physical and raw memory, the guest's memory layout, VTLs and operating system, nested virtualization, cache limit |
| `Vp` | A virtual processor: architecture, paging mode, registers, address translation, virtual memory, the Windows kernel and other PE images, VTL state, nested host mode, memory fixes |
| `Symbols` | Guest symbols, unloaded on drop: modules, type sizes and fields, global variables, call stacks |
| `X64Register`, `Arm64Register`, `RegisterValue` | Typed register names and values |
| `locate_saved_state_files`, `SavedStateFiles` | Find a virtual machine's saved state files through Hyper-V |
| `apply_pending_replay_log` | Write a `.vmrs` file's pending replay log into the file |
| `load_provider` | Pick the DLL with the API |

Every error is a [`winerror_rs::Error`](https://docs.rs/winerror-rs), which carries the `HRESULT` and its system message. The saved state specific codes, such as `VM_SAVED_STATE_DUMP_E_VA_NOT_MAPPED`, are in `codes`.

## Design

- The public API takes and returns Rust types only. windows-sys is an internal detail, and CI checks that none of its types appear in the documentation.
- Handles close themselves: `SavedState` and `Symbols` release on drop, and `Symbols` borrows the `SavedState` it came from.
- `SavedState` is `Send` but not `Sync`: the provider keeps per-handle caches. Threads that read the same file each open it.
- Only one `Symbols` exists at a time in a program. The provider keeps the symbols of all saved states in one place, where those of two guests would mix.
- Callbacks into Rust (`scan_for_dos_images`, `set_debug_callback`) catch panics instead of unwinding into the DLL.

## What is tested

CI reads the saved states of two virtual machines: one that was only started, and a Windows Server 2025 guest that CI makes itself. Not tested are guests on Arm64, 32-bit guests with an operating system, Linux guests, Virtual Trust Level 1, nested guests, files with a pending replay log, and `locate_saved_state_files`.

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
| `guest_physical_memory_chunks() -> (u64, Vec<GpaMemoryChunk>)` | `memory_ranges() -> &[Range<u64>]`, in bytes |
| `guest_physical_address_to_raw_saved_memory_offset(gpa)` | `physical_to_raw_offset(gpa) -> Option<u64>` |
| `read_guest_raw_saved_memory(offset, buf)` | `read_raw(offset, buf)` |
| `guest_raw_saved_memory_size()` | `raw_memory_size()` |
| `locate_saved_state_files(vm, snapshot) -> VmSavedStateFile` | `locate_saved_state_files(vm, Option<&str>) -> SavedStateFiles` |
| `apply_pending_replay_log(&str)` | `apply_pending_replay_log(impl AsRef<Path>)` |
| `ResultCode`, `VmSavedStateDumpResult<T>` | `winerror_rs::Error`, `winerror_rs::Result<T>` |
| `VirtualProcessorArch`, `PagingMode` | `Architecture`, `PagingMode` |
| `WIN10SDK_PATH`, `WIN10SDK_VERSION` and the copied DLL | Gone: the crate finds the DLL of an installed SDK. Delete a copy of the old one next to the program |

Registers have one numbering now, and x86 guests use the `X64Register` names: `X64Register::Rcx` reads `ECX` in its low 32 bits. Registers with several parts are one value: `Idtr` has what `BaseIdtr` had in `.table().base`, `Cs` has `SegCs` in `.segment().selector`, `Fs` has `BaseFs` in `.segment().base`, and the halves of an `XMM` register are in `.u128()`.

## Development

```text
git clone https://github.com/rafawo/vmsavedstatetodump-rs.git
cd vmsavedstatetodump-rs
cargo test
```

On Windows the tests read the saved states in `tests/`, for which the Windows SDK must be installed. `tests/guest.rs` needs the saved state of a running Windows guest and Microsoft's symbol server, so its tests are ignored by default. That file says how to run them, and `tests/guest/` has a program that makes such a saved state.

## Changelog

The same entries are in [CHANGELOG.md](CHANGELOG.md).

### 0.3.0 - Unreleased

A rewrite on [windows-sys](https://crates.io/crates/windows-sys) 0.101 that covers the whole saved state API. Breaking: see [Migrating from 0.2](#migrating-from-02).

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
