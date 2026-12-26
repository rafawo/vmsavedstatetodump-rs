// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! Safe, idiomatic access to Hyper-V saved state files.
//!
//! When Hyper-V saves or checkpoints a virtual machine, it writes the guest's
//! memory and processor state to a `.vmrs` file (or, before Windows 10
//! version 1607, a `.bin` and a `.vsv` file). This crate reads those files
//! through the VM Saved State Dump Provider API of the Windows SDK: virtual
//! processor registers, paging mode, address translation, guest memory, guest
//! OS details and, with symbols loaded, global variables, type layouts and
//! call stacks.
//!
//! ```no_run
//! # #[cfg(not(windows))] fn main() {}
//! # #[cfg(windows)]
//! # fn main() -> winerror_rs::Result<()> {
//! use vmsavedstatedump_rs::{SavedState, X64Register};
//!
//! let state = SavedState::open_vmrs(r"C:\VMs\test\Virtual Machines\vm.vmrs")?;
//! for vp in state.vps()? {
//!     let rip = vp.register(X64Register::Rip)?.u64();
//!     println!("VP {}: {:?}, {:?}, RIP {rip:#x}", vp.id(), vp.architecture()?, vp.paging_mode()?);
//! }
//!
//! let mut page = [0u8; 4096];
//! let read = state.read_physical(0x1000, &mut page)?;
//! println!("read {read} bytes of guest memory");
//! # Ok(())
//! # }
//! ```
//!
//! # Requirements
//!
//! The API lives in `vmsavedstatedumpprovider.dll`, which ships with the
//! Windows SDK (`Windows Kits\10\bin\<version>\x64`), not with Windows. A
//! program using this crate needs that DLL next to its executable or on
//! `PATH`, or Windows refuses to start it.
//!
//! The crate builds on every target, so code using it can be checked on any
//! OS, but everything that reads a saved state is Windows only. Every error is
//! a [`winerror_rs::Error`].

#[cfg(windows)]
mod saved_state;
#[cfg(windows)]
mod symbols;

pub mod registers;
pub mod types;

pub use registers::{Arm64Register, Register, RegisterValue, X64Register};
#[cfg(windows)]
pub use saved_state::{
    MemoryChunks, SavedState, SavedStateFiles, Vp, apply_pending_replay_log,
    locate_saved_state_files,
};
#[cfg(windows)]
pub use symbols::Symbols;
pub use types::{
    Architecture, DosImage, GlobalVariable, GuestOs, GuestOsVendor, MemoryChunk, MicrosoftOs,
    Module, OpenSourceOs, PagingMode, VtlSet,
};
pub use winerror_rs::{Error, HResult, Result};
