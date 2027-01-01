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
//! memory and processor state to a `.vmrs` file (or a `.bin` and a `.vsv` file,
//! for virtual machines that still have the configuration version of Windows
//! Server 2012 R2 or an older one). This crate reads those files through the VM
//! Saved State Dump Provider API of the Windows SDK: virtual processor
//! registers, paging mode, address translation, guest memory, guest OS details
//! and, with symbols loaded, global variables, type layouts and call stacks.
//!
//! ```no_run
//! # #[cfg(not(windows))] fn main() {}
//! # #[cfg(windows)]
//! # fn main() -> vmsavedstatedump_rs::Result<()> {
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
//! The API is in `vmsavedstatedumpprovider.dll`, which comes with the Windows
//! SDK and not with Windows. It must be from the SDK for Windows 11, 10.0.22000,
//! or a newer one. The crate loads it when it first needs it: from the folder of
//! the program or one on `PATH`, or else from the newest Windows SDK on the
//! computer. `load_provider` picks another one.
//!
//! The crate builds on every target, so code using it can be checked on any
//! OS, but everything that reads a saved state is Windows only. Every error is
//! an [`Error`], whose code can be compared with those in [`codes`].

#[cfg(windows)]
mod provider;
#[cfg(windows)]
mod saved_state;
#[cfg(windows)]
mod symbols;

mod registers;
mod types;

#[cfg(windows)]
pub use provider::load_provider;
pub use registers::{
    Arm64Register, DescriptorTable, FpControlStatus, Register, RegisterValue, Segment, X64Register,
    XmmControlStatus,
};
#[cfg(windows)]
pub use saved_state::{
    SavedState, SavedStateFiles, Vp, apply_pending_replay_log, locate_saved_state_files,
};
#[cfg(windows)]
pub use symbols::Symbols;
pub use types::{
    Architecture, DosImage, GlobalVariable, GuestOs, GuestOsVendor, MicrosoftOs, Module,
    OpenSourceOs, PagingMode, Translation, TypeField, VtlSet,
};
pub use winerror_rs::{Error, HResult, Result, codes};
