// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! The saved state file and its virtual processors.

use core::cell::{Cell, OnceCell, RefCell};
use core::ffi::{CStr, c_void};
use core::marker::PhantomData;
use core::ops::{ControlFlow, Range};
use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use windows_sys::Win32::System::Hypervisor as sys;
use winerror_rs::{Error, Result, codes};
use winutils_rs::mem::LocalMem;
use winutils_rs::wide;

use crate::provider;
use crate::registers::{Arm64Register, Register, RegisterValue, X64Register};
use crate::symbols::dbghelp;
use crate::types::{Architecture, DosImage, GuestOs, PagingMode, Translation, VtlSet};

// The register enums are written out by hand so they build on every target;
// these checks keep them in step with the Windows SDK numbering.
const _: () = {
    assert!(X64Register::Rax.id() == sys::X64_RegisterRax as u32);
    assert!(X64Register::Rcx.id() == sys::X64_RegisterRcx as u32);
    assert!(X64Register::Rdx.id() == sys::X64_RegisterRdx as u32);
    assert!(X64Register::Rbx.id() == sys::X64_RegisterRbx as u32);
    assert!(X64Register::Rsp.id() == sys::X64_RegisterRsp as u32);
    assert!(X64Register::Rbp.id() == sys::X64_RegisterRbp as u32);
    assert!(X64Register::Rsi.id() == sys::X64_RegisterRsi as u32);
    assert!(X64Register::Rdi.id() == sys::X64_RegisterRdi as u32);
    assert!(X64Register::R8.id() == sys::X64_RegisterR8 as u32);
    assert!(X64Register::R9.id() == sys::X64_RegisterR9 as u32);
    assert!(X64Register::R10.id() == sys::X64_RegisterR10 as u32);
    assert!(X64Register::R11.id() == sys::X64_RegisterR11 as u32);
    assert!(X64Register::R12.id() == sys::X64_RegisterR12 as u32);
    assert!(X64Register::R13.id() == sys::X64_RegisterR13 as u32);
    assert!(X64Register::R14.id() == sys::X64_RegisterR14 as u32);
    assert!(X64Register::R15.id() == sys::X64_RegisterR15 as u32);
    assert!(X64Register::Rip.id() == sys::X64_RegisterRip as u32);
    assert!(X64Register::Rflags.id() == sys::X64_RegisterRFlags as u32);
    assert!(X64Register::Xmm0.id() == sys::X64_RegisterXmm0 as u32);
    assert!(X64Register::Xmm1.id() == sys::X64_RegisterXmm1 as u32);
    assert!(X64Register::Xmm2.id() == sys::X64_RegisterXmm2 as u32);
    assert!(X64Register::Xmm3.id() == sys::X64_RegisterXmm3 as u32);
    assert!(X64Register::Xmm4.id() == sys::X64_RegisterXmm4 as u32);
    assert!(X64Register::Xmm5.id() == sys::X64_RegisterXmm5 as u32);
    assert!(X64Register::Xmm6.id() == sys::X64_RegisterXmm6 as u32);
    assert!(X64Register::Xmm7.id() == sys::X64_RegisterXmm7 as u32);
    assert!(X64Register::Xmm8.id() == sys::X64_RegisterXmm8 as u32);
    assert!(X64Register::Xmm9.id() == sys::X64_RegisterXmm9 as u32);
    assert!(X64Register::Xmm10.id() == sys::X64_RegisterXmm10 as u32);
    assert!(X64Register::Xmm11.id() == sys::X64_RegisterXmm11 as u32);
    assert!(X64Register::Xmm12.id() == sys::X64_RegisterXmm12 as u32);
    assert!(X64Register::Xmm13.id() == sys::X64_RegisterXmm13 as u32);
    assert!(X64Register::Xmm14.id() == sys::X64_RegisterXmm14 as u32);
    assert!(X64Register::Xmm15.id() == sys::X64_RegisterXmm15 as u32);
    assert!(X64Register::FpMmx0.id() == sys::X64_RegisterFpMmx0 as u32);
    assert!(X64Register::FpMmx1.id() == sys::X64_RegisterFpMmx1 as u32);
    assert!(X64Register::FpMmx2.id() == sys::X64_RegisterFpMmx2 as u32);
    assert!(X64Register::FpMmx3.id() == sys::X64_RegisterFpMmx3 as u32);
    assert!(X64Register::FpMmx4.id() == sys::X64_RegisterFpMmx4 as u32);
    assert!(X64Register::FpMmx5.id() == sys::X64_RegisterFpMmx5 as u32);
    assert!(X64Register::FpMmx6.id() == sys::X64_RegisterFpMmx6 as u32);
    assert!(X64Register::FpMmx7.id() == sys::X64_RegisterFpMmx7 as u32);
    assert!(X64Register::FpControlStatus.id() == sys::X64_RegisterFpControlStatus as u32);
    assert!(X64Register::XmmControlStatus.id() == sys::X64_RegisterXmmControlStatus as u32);
    assert!(X64Register::Cr0.id() == sys::X64_RegisterCr0 as u32);
    assert!(X64Register::Cr2.id() == sys::X64_RegisterCr2 as u32);
    assert!(X64Register::Cr3.id() == sys::X64_RegisterCr3 as u32);
    assert!(X64Register::Cr4.id() == sys::X64_RegisterCr4 as u32);
    assert!(X64Register::Cr8.id() == sys::X64_RegisterCr8 as u32);
    assert!(X64Register::Efer.id() == sys::X64_RegisterEfer as u32);
    assert!(X64Register::Dr0.id() == sys::X64_RegisterDr0 as u32);
    assert!(X64Register::Dr1.id() == sys::X64_RegisterDr1 as u32);
    assert!(X64Register::Dr2.id() == sys::X64_RegisterDr2 as u32);
    assert!(X64Register::Dr3.id() == sys::X64_RegisterDr3 as u32);
    assert!(X64Register::Dr6.id() == sys::X64_RegisterDr6 as u32);
    assert!(X64Register::Dr7.id() == sys::X64_RegisterDr7 as u32);
    assert!(X64Register::Es.id() == sys::X64_RegisterEs as u32);
    assert!(X64Register::Cs.id() == sys::X64_RegisterCs as u32);
    assert!(X64Register::Ss.id() == sys::X64_RegisterSs as u32);
    assert!(X64Register::Ds.id() == sys::X64_RegisterDs as u32);
    assert!(X64Register::Fs.id() == sys::X64_RegisterFs as u32);
    assert!(X64Register::Gs.id() == sys::X64_RegisterGs as u32);
    assert!(X64Register::Ldtr.id() == sys::X64_RegisterLdtr as u32);
    assert!(X64Register::Tr.id() == sys::X64_RegisterTr as u32);
    assert!(X64Register::Idtr.id() == sys::X64_RegisterIdtr as u32);
    assert!(X64Register::Gdtr.id() == sys::X64_RegisterGdtr as u32);
    assert!(Arm64Register::X0.id() == sys::ARM64_RegisterX0 as u32);
    assert!(Arm64Register::X1.id() == sys::ARM64_RegisterX1 as u32);
    assert!(Arm64Register::X2.id() == sys::ARM64_RegisterX2 as u32);
    assert!(Arm64Register::X3.id() == sys::ARM64_RegisterX3 as u32);
    assert!(Arm64Register::X4.id() == sys::ARM64_RegisterX4 as u32);
    assert!(Arm64Register::X5.id() == sys::ARM64_RegisterX5 as u32);
    assert!(Arm64Register::X6.id() == sys::ARM64_RegisterX6 as u32);
    assert!(Arm64Register::X7.id() == sys::ARM64_RegisterX7 as u32);
    assert!(Arm64Register::X8.id() == sys::ARM64_RegisterX8 as u32);
    assert!(Arm64Register::X9.id() == sys::ARM64_RegisterX9 as u32);
    assert!(Arm64Register::X10.id() == sys::ARM64_RegisterX10 as u32);
    assert!(Arm64Register::X11.id() == sys::ARM64_RegisterX11 as u32);
    assert!(Arm64Register::X12.id() == sys::ARM64_RegisterX12 as u32);
    assert!(Arm64Register::X13.id() == sys::ARM64_RegisterX13 as u32);
    assert!(Arm64Register::X14.id() == sys::ARM64_RegisterX14 as u32);
    assert!(Arm64Register::X15.id() == sys::ARM64_RegisterX15 as u32);
    assert!(Arm64Register::X16.id() == sys::ARM64_RegisterX16 as u32);
    assert!(Arm64Register::X17.id() == sys::ARM64_RegisterX17 as u32);
    assert!(Arm64Register::X18.id() == sys::ARM64_RegisterX18 as u32);
    assert!(Arm64Register::X19.id() == sys::ARM64_RegisterX19 as u32);
    assert!(Arm64Register::X20.id() == sys::ARM64_RegisterX20 as u32);
    assert!(Arm64Register::X21.id() == sys::ARM64_RegisterX21 as u32);
    assert!(Arm64Register::X22.id() == sys::ARM64_RegisterX22 as u32);
    assert!(Arm64Register::X23.id() == sys::ARM64_RegisterX23 as u32);
    assert!(Arm64Register::X24.id() == sys::ARM64_RegisterX24 as u32);
    assert!(Arm64Register::X25.id() == sys::ARM64_RegisterX25 as u32);
    assert!(Arm64Register::X26.id() == sys::ARM64_RegisterX26 as u32);
    assert!(Arm64Register::X27.id() == sys::ARM64_RegisterX27 as u32);
    assert!(Arm64Register::X28.id() == sys::ARM64_RegisterX28 as u32);
    assert!(Arm64Register::Fp.id() == sys::ARM64_RegisterXFp as u32);
    assert!(Arm64Register::Lr.id() == sys::ARM64_RegisterXLr as u32);
    assert!(Arm64Register::Pc.id() == sys::ARM64_RegisterPc as u32);
    assert!(Arm64Register::SpEl0.id() == sys::ARM64_RegisterSpEl0 as u32);
    assert!(Arm64Register::SpEl1.id() == sys::ARM64_RegisterSpEl1 as u32);
    assert!(Arm64Register::Cpsr.id() == sys::ARM64_RegisterCpsr as u32);
    assert!(Arm64Register::Q0.id() == sys::ARM64_RegisterQ0 as u32);
    assert!(Arm64Register::Q1.id() == sys::ARM64_RegisterQ1 as u32);
    assert!(Arm64Register::Q2.id() == sys::ARM64_RegisterQ2 as u32);
    assert!(Arm64Register::Q3.id() == sys::ARM64_RegisterQ3 as u32);
    assert!(Arm64Register::Q4.id() == sys::ARM64_RegisterQ4 as u32);
    assert!(Arm64Register::Q5.id() == sys::ARM64_RegisterQ5 as u32);
    assert!(Arm64Register::Q6.id() == sys::ARM64_RegisterQ6 as u32);
    assert!(Arm64Register::Q7.id() == sys::ARM64_RegisterQ7 as u32);
    assert!(Arm64Register::Q8.id() == sys::ARM64_RegisterQ8 as u32);
    assert!(Arm64Register::Q9.id() == sys::ARM64_RegisterQ9 as u32);
    assert!(Arm64Register::Q10.id() == sys::ARM64_RegisterQ10 as u32);
    assert!(Arm64Register::Q11.id() == sys::ARM64_RegisterQ11 as u32);
    assert!(Arm64Register::Q12.id() == sys::ARM64_RegisterQ12 as u32);
    assert!(Arm64Register::Q13.id() == sys::ARM64_RegisterQ13 as u32);
    assert!(Arm64Register::Q14.id() == sys::ARM64_RegisterQ14 as u32);
    assert!(Arm64Register::Q15.id() == sys::ARM64_RegisterQ15 as u32);
    assert!(Arm64Register::Q16.id() == sys::ARM64_RegisterQ16 as u32);
    assert!(Arm64Register::Q17.id() == sys::ARM64_RegisterQ17 as u32);
    assert!(Arm64Register::Q18.id() == sys::ARM64_RegisterQ18 as u32);
    assert!(Arm64Register::Q19.id() == sys::ARM64_RegisterQ19 as u32);
    assert!(Arm64Register::Q20.id() == sys::ARM64_RegisterQ20 as u32);
    assert!(Arm64Register::Q21.id() == sys::ARM64_RegisterQ21 as u32);
    assert!(Arm64Register::Q22.id() == sys::ARM64_RegisterQ22 as u32);
    assert!(Arm64Register::Q23.id() == sys::ARM64_RegisterQ23 as u32);
    assert!(Arm64Register::Q24.id() == sys::ARM64_RegisterQ24 as u32);
    assert!(Arm64Register::Q25.id() == sys::ARM64_RegisterQ25 as u32);
    assert!(Arm64Register::Q26.id() == sys::ARM64_RegisterQ26 as u32);
    assert!(Arm64Register::Q27.id() == sys::ARM64_RegisterQ27 as u32);
    assert!(Arm64Register::Q28.id() == sys::ARM64_RegisterQ28 as u32);
    assert!(Arm64Register::Q29.id() == sys::ARM64_RegisterQ29 as u32);
    assert!(Arm64Register::Q30.id() == sys::ARM64_RegisterQ30 as u32);
    assert!(Arm64Register::Q31.id() == sys::ARM64_RegisterQ31 as u32);
    assert!(Arm64Register::FpStatus.id() == sys::ARM64_RegisterFpStatus as u32);
    assert!(Arm64Register::FpControl.id() == sys::ARM64_RegisterFpControl as u32);
    assert!(Arm64Register::EsrEl1.id() == sys::ARM64_RegisterEsrEl1 as u32);
    assert!(Arm64Register::SpsrEl1.id() == sys::ARM64_RegisterSpsrEl1 as u32);
    assert!(Arm64Register::FarEl1.id() == sys::ARM64_RegisterFarEl1 as u32);
    assert!(Arm64Register::ParEl1.id() == sys::ARM64_RegisterParEl1 as u32);
    assert!(Arm64Register::ElrEl1.id() == sys::ARM64_RegisterElrEl1 as u32);
    assert!(Arm64Register::Ttbr0El1.id() == sys::ARM64_RegisterTtbr0El1 as u32);
    assert!(Arm64Register::Ttbr1El1.id() == sys::ARM64_RegisterTtbr1El1 as u32);
    assert!(Arm64Register::VbarEl1.id() == sys::ARM64_RegisterVbarEl1 as u32);
    assert!(Arm64Register::SctlrEl1.id() == sys::ARM64_RegisterSctlrEl1 as u32);
    assert!(Arm64Register::ActlrEl1.id() == sys::ARM64_RegisterActlrEl1 as u32);
    assert!(Arm64Register::TcrEl1.id() == sys::ARM64_RegisterTcrEl1 as u32);
    assert!(Arm64Register::MairEl1.id() == sys::ARM64_RegisterMairEl1 as u32);
    assert!(Arm64Register::AmairEl1.id() == sys::ARM64_RegisterAmairEl1 as u32);
    assert!(Arm64Register::TpidrEl0.id() == sys::ARM64_RegisterTpidrEl0 as u32);
    assert!(Arm64Register::TpidrroEl0.id() == sys::ARM64_RegisterTpidrroEl0 as u32);
    assert!(Arm64Register::TpidrEl1.id() == sys::ARM64_RegisterTpidrEl1 as u32);
    assert!(Arm64Register::ContextIdrEl1.id() == sys::ARM64_RegisterContextIdrEl1 as u32);
    assert!(Arm64Register::CpacrEl1.id() == sys::ARM64_RegisterCpacrEl1 as u32);
    assert!(Arm64Register::CsselrEl1.id() == sys::ARM64_RegisterCsselrEl1 as u32);
    assert!(Arm64Register::CntkctlEl1.id() == sys::ARM64_RegisterCntkctlEl1 as u32);
    assert!(Arm64Register::CntvCvalEl0.id() == sys::ARM64_RegisterCntvCvalEl0 as u32);
    assert!(Arm64Register::CntvCtlEl0.id() == sys::ARM64_RegisterCntvCtlEl0 as u32);
};

const _: () = assert!(core::mem::size_of::<sys::VIRTUAL_PROCESSOR_REGISTER>() == 16);

/// Encodes text for a `PCSTR` argument.
pub(crate) fn c_str(text: &str) -> Result<CString> {
    CString::new(text).map_err(|_| {
        Error::with_detail(
            codes::E_INVALIDARG,
            format!("{text:?} contains a NUL character"),
        )
    })
}

/// Decodes an optional ANSI string the API returned.
///
/// # Safety
///
/// `ptr` must be null or point to a NUL-terminated string.
pub(crate) unsafe fn from_c_str(ptr: *const u8) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: forwarded to the caller.
    unsafe { CStr::from_ptr(ptr.cast()) }
        .to_string_lossy()
        .into_owned()
}

/// Turns a `LocalAlloc`'d string the API returned into a `String`.
pub(crate) fn take_local_string(text: &LocalMem<u16>) -> String {
    // SAFETY: the API returns null or a NUL-terminated UTF-16 string.
    unsafe { text.to_string_lossy() }
}

fn take_local_path(text: &LocalMem<u16>) -> Option<PathBuf> {
    // SAFETY: the API returns null or a NUL-terminated UTF-16 string.
    let units = unsafe { wide::wide_slice(text.as_ptr()) };
    (!units.is_empty()).then(|| PathBuf::from(wide::os_from_wide(units)))
}

/// Fills `buffer` with calls of `read`, which gets where to go on, a part of
/// the buffer and its size. The API's sizes have 32 bits, so a larger buffer
/// needs several. Ends with the first part that isn't filled, and returns the
/// number of bytes read.
fn read_parts(
    start: u64,
    buffer: &mut [u8],
    mut read: impl FnMut(u64, &mut [u8], u32) -> Result<u32>,
) -> Result<usize> {
    const PART: usize = 1 << 30;
    let mut done = 0;
    for part in buffer.chunks_mut(PART) {
        let got = read(start + done as u64, part, part.len() as u32)? as usize;
        done += got;
        if got < part.len() {
            break;
        }
    }
    Ok(done)
}

/// The files that make up a virtual machine's saved state.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SavedStateFiles {
    /// A single `.vmrs` file, as virtual machines have since Windows 10 and
    /// Windows Server 2016.
    Vmrs(PathBuf),
    /// A `.bin` memory file and a `.vsv` device state file. Virtual machines
    /// from older versions of Windows have them until their configuration
    /// version is upgraded.
    BinVsv {
        /// The `.bin` file.
        bin: PathBuf,
        /// The `.vsv` file.
        vsv: PathBuf,
    },
}

impl SavedStateFiles {
    /// Opens the files.
    pub fn open(&self) -> Result<SavedState> {
        match self {
            SavedStateFiles::Vmrs(vmrs) => SavedState::open_vmrs(vmrs),
            SavedStateFiles::BinVsv { bin, vsv } => SavedState::open_bin_vsv(bin, vsv),
        }
    }
}

/// Finds the saved state files of a virtual machine on this host, or of one of
/// its checkpoints.
///
/// This asks Hyper-V through WMI, so it fails on a host without Hyper-V, and
/// usually needs administrator rights.
pub fn locate_saved_state_files(
    vm_name: &str,
    checkpoint: Option<&str>,
) -> Result<SavedStateFiles> {
    let vm_name = wide::argument(vm_name)?;
    let checkpoint = checkpoint.map(wide::argument).transpose()?;
    let mut bin = LocalMem::<u16>::null();
    let mut vsv = LocalMem::<u16>::null();
    let mut vmrs = LocalMem::<u16>::null();
    // SAFETY: the strings are NUL-terminated and outlive the call; the out
    // pointers receive LocalAlloc'd strings that the LocalMem owners free.
    unsafe {
        provider::LocateSavedStateFiles(
            vm_name.as_ptr(),
            checkpoint
                .as_ref()
                .map_or(core::ptr::null(), |name| name.as_ptr()),
            bin.as_out_ptr(),
            vsv.as_out_ptr(),
            vmrs.as_out_ptr(),
        )
    }?;
    if let Some(vmrs) = take_local_path(&vmrs) {
        return Ok(SavedStateFiles::Vmrs(vmrs));
    }
    match (take_local_path(&bin), take_local_path(&vsv)) {
        (Some(bin), Some(vsv)) => Ok(SavedStateFiles::BinVsv { bin, vsv }),
        _ => Err(Error::with_detail(
            codes::ERROR_FILE_NOT_FOUND,
            "Hyper-V reported no saved state files for this virtual machine",
        )),
    }
}

/// Applies the pending replay log of a `.vmrs` file to the file itself.
///
/// A `.vmrs` file can end with changes that were logged but not yet written
/// in place. The API opens the file exclusively, so nothing else may have it
/// open.
pub fn apply_pending_replay_log(vmrs: impl AsRef<Path>) -> Result<()> {
    let vmrs = wide::argument(vmrs.as_ref())?;
    // SAFETY: the path is NUL-terminated and outlives the call.
    unsafe { provider::ApplyPendingSavedStateFileReplayLog(vmrs.as_ptr()) }
}

/// An open saved state, released on drop. Its files are locked until then.
///
/// Reads go through `&self`. The type is [`Send`] but not [`Sync`]: the
/// provider keeps per-handle caches, so use one `SavedState` per thread.
#[derive(Debug)]
pub struct SavedState {
    handle: *mut c_void,
    /// Whether there is a [`Symbols`](crate::Symbols) of this saved state.
    pub(crate) symbols: Cell<bool>,
    /// The processors with a paging mode that the caller picked.
    forced_paging: RefCell<BTreeSet<u32>>,
    /// Where the guest has memory, once something asked for it.
    memory: OnceCell<Vec<Range<u64>>>,
}

// SAFETY: the handle is not tied to the thread that opened it.
unsafe impl Send for SavedState {}

impl Drop for SavedState {
    fn drop(&mut self) {
        // The symbols were leaked instead of dropped.
        if self.symbols.get() {
            dbghelp().release(self.handle);
        }
        // SAFETY: the handle is valid and released exactly once. Nothing can
        // be done about a failure here.
        let _ = unsafe { provider::ReleaseSavedStateFiles(self.handle) };
    }
}

macro_rules! out_call {
    ($ty:ty, |$out:ident| $call:expr) => {{
        let mut $out: $ty = Default::default();
        // SAFETY: the handle is valid for the lifetime of the borrow, and the
        // out pointer is a valid, writable local.
        unsafe { $call }.map(|()| $out)
    }};
}
pub(crate) use out_call;

impl SavedState {
    fn new(handle: *mut c_void) -> Self {
        Self {
            handle,
            symbols: Cell::new(false),
            forced_paging: RefCell::default(),
            memory: OnceCell::new(),
        }
    }

    /// Opens a `.vmrs` saved state file.
    pub fn open_vmrs(vmrs: impl AsRef<Path>) -> Result<Self> {
        let vmrs = wide::argument(vmrs.as_ref())?;
        let mut handle = core::ptr::null_mut();
        // SAFETY: the path is NUL-terminated and outlives the call.
        unsafe { provider::LoadSavedStateFile(vmrs.as_ptr(), &mut handle) }?;
        Ok(Self::new(handle))
    }

    /// Opens a saved state stored as a `.bin` and a `.vsv` file.
    pub fn open_bin_vsv(bin: impl AsRef<Path>, vsv: impl AsRef<Path>) -> Result<Self> {
        let bin = wide::argument(bin.as_ref())?;
        let vsv = wide::argument(vsv.as_ref())?;
        let mut handle = core::ptr::null_mut();
        // SAFETY: the paths are NUL-terminated and outlive the call.
        unsafe { provider::LoadSavedStateFiles(bin.as_ptr(), vsv.as_ptr(), &mut handle) }?;
        Ok(Self::new(handle))
    }

    pub(crate) fn raw(&self) -> *mut c_void {
        self.handle
    }

    /// The number of virtual processors.
    pub fn vp_count(&self) -> Result<u32> {
        out_call!(u32, |count| provider::GetVpCount(self.handle, &mut count))
    }

    /// A virtual processor by index. The index is checked by the calls made
    /// on it, not here.
    pub fn vp(&self, id: u32) -> Vp<'_> {
        Vp { state: self, id }
    }

    /// Every virtual processor.
    pub fn vps(&self) -> Result<impl ExactSizeIterator<Item = Vp<'_>> + '_> {
        Ok((0..self.vp_count()?).map(move |id| self.vp(id)))
    }

    /// Reads guest physical memory at `address` into `buffer` and returns the
    /// number of bytes read. It's less than asked for only where the memory
    /// ends, or has a gap (see [`memory_ranges`](Self::memory_ranges)), and 0
    /// for an address without memory.
    pub fn read_physical(&self, address: u64, buffer: &mut [u8]) -> Result<usize> {
        let mut done = 0;
        // The provider itself goes on at a gap, with the memory behind it.
        while let Some(range) = self.memory_at(address.saturating_add(done as u64))? {
            let address = address + done as u64;
            let left = usize::try_from(range.end - address).unwrap_or(usize::MAX);
            let len = left.min(buffer.len() - done);
            let read = read_parts(address, &mut buffer[done..][..len], |address, part, len| {
                let mut read = 0u32;
                // SAFETY: the buffer is writable for the length passed.
                unsafe {
                    provider::ReadGuestPhysicalAddress(
                        self.handle,
                        address,
                        part.as_mut_ptr().cast(),
                        len,
                        &mut read,
                    )
                }?;
                Ok(read)
            })?;
            done += read;
            if read < len || done == buffer.len() {
                break;
            }
        }
        Ok(done)
    }

    /// The guest physical addresses that the saved state has memory for, lowest
    /// first. There are gaps between them where the guest has devices.
    pub fn memory_ranges(&self) -> Result<&[Range<u64>]> {
        match self.memory.get() {
            Some(ranges) => Ok(ranges),
            None => {
                let ranges = self.query_memory_ranges()?;
                Ok(self.memory.get_or_init(|| ranges))
            }
        }
    }

    /// The range of memory with `address`.
    fn memory_at(&self, address: u64) -> Result<Option<&Range<u64>>> {
        let mut ranges = self.memory_ranges()?.iter();
        Ok(ranges.find(|range| range.contains(&address)))
    }

    fn query_memory_ranges(&self) -> Result<Vec<Range<u64>>> {
        let mut page_size = 0u64;
        let mut count = 0u64;
        // SAFETY: a null chunk buffer asks only for the count and page size.
        let first = unsafe {
            provider::GetGuestPhysicalMemoryChunks(
                self.handle,
                &mut page_size,
                core::ptr::null_mut(),
                &mut count,
            )
        };
        if count == 0 {
            first?;
            return Ok(Vec::new());
        }
        let len = usize::try_from(count).map_err(|_| Error::new(codes::E_OUTOFMEMORY))?;
        let mut chunks = vec![sys::GPA_MEMORY_CHUNK::default(); len];
        // SAFETY: the buffer holds `count` chunks.
        unsafe {
            provider::GetGuestPhysicalMemoryChunks(
                self.handle,
                &mut page_size,
                chunks.as_mut_ptr(),
                &mut count,
            )
        }?;
        chunks.truncate(usize::try_from(count).unwrap_or(len));
        let mut ranges: Vec<_> = chunks
            .into_iter()
            .map(|chunk| {
                let start = chunk.GuestPhysicalStartPageIndex * page_size;
                start..start + chunk.PageCount * page_size
            })
            .collect();
        ranges.sort_by_key(|range| range.start);
        Ok(ranges)
    }

    /// The size of the guest memory stored in the file, in bytes.
    pub fn raw_memory_size(&self) -> Result<u64> {
        out_call!(u64, |size| provider::GetGuestRawSavedMemorySize(
            self.handle,
            &mut size
        ))
    }

    /// The offset in the stored memory, as [`read_raw`](Self::read_raw) takes
    /// it, of a guest physical address. `None` if there is no memory at the
    /// address.
    pub fn physical_to_raw_offset(&self, address: u64) -> Result<Option<u64>> {
        // The provider itself has one for the page behind a range too.
        if self.memory_at(address)?.is_none() {
            return Ok(None);
        }
        out_call!(u64, |offset| {
            provider::GuestPhysicalAddressToRawSavedMemoryOffset(self.handle, address, &mut offset)
        })
        .map(Some)
    }

    /// Reads the stored guest memory as one flat range, whatever the guest's
    /// physical layout, and returns the number of bytes read. It's less than
    /// asked for only at the end of the memory.
    pub fn read_raw(&self, offset: u64, buffer: &mut [u8]) -> Result<usize> {
        read_parts(offset, buffer, |offset, part, len| {
            let mut read = 0u32;
            // SAFETY: the buffer is writable for the length passed.
            unsafe {
                provider::ReadGuestRawSavedMemory(
                    self.handle,
                    offset,
                    part.as_mut_ptr().cast(),
                    len,
                    &mut read,
                )
            }?;
            Ok(read)
        })
    }

    /// The Virtual Trust Levels the guest enabled.
    pub fn guest_enabled_vtls(&self) -> Result<VtlSet> {
        out_call!(u32, |bits| provider::GetGuestEnabledVirtualTrustLevels(
            self.handle,
            &mut bits
        ))
        .map(VtlSet::from_bits)
    }

    /// The operating system the guest reported for a Virtual Trust Level. Fails
    /// with `E_INVALIDARG` for a level that the guest doesn't use.
    pub fn guest_os(&self, vtl: u8) -> Result<GuestOs> {
        out_call!(sys::GUEST_OS_INFO, |info| provider::GetGuestOsInfo(
            self.handle,
            vtl,
            &mut info
        ))
        // SAFETY: every bit pattern is a valid u64.
        .map(|info| GuestOs::from_raw(unsafe { info.AsUINT64 }))
    }

    /// Whether the guest ran its own hypervisor (nested virtualization) on at
    /// least one of its processors.
    pub fn is_nested_virtualization_enabled(&self) -> Result<bool> {
        out_call!(i32, |enabled| provider::IsNestedVirtualizationEnabled(
            self.handle,
            &mut enabled
        ))
        .map(|enabled| enabled != 0)
    }

    /// How many blocks of the file the provider keeps in memory.
    pub fn memory_block_cache_limit(&self) -> Result<u64> {
        out_call!(u64, |limit| provider::GetMemoryBlockCacheLimit(
            self.handle,
            &mut limit
        ))
    }

    /// Sets how many blocks of the file the provider keeps in memory. A block
    /// has 1 MiB of the guest's memory. The default is 0, so that every read
    /// goes to the file: raise it before many small reads. Going back to 0
    /// frees them.
    pub fn set_memory_block_cache_limit(&self, limit: u64) -> Result<()> {
        // SAFETY: the handle is valid for the lifetime of self.
        unsafe { provider::SetMemoryBlockCacheLimit(self.handle, limit) }
    }
}

/// A virtual processor of a [`SavedState`].
#[derive(Clone, Copy, Debug)]
pub struct Vp<'a> {
    state: &'a SavedState,
    id: u32,
}

impl Vp<'_> {
    /// The index of the virtual processor.
    pub fn id(&self) -> u32 {
        self.id
    }

    fn handle(&self) -> *mut c_void {
        self.state.handle
    }

    /// The processor's architecture.
    pub fn architecture(&self) -> Result<Architecture> {
        out_call!(i32, |arch| provider::GetArchitecture(
            self.handle(),
            self.id,
            &mut arch
        ))
        .map(Architecture::from_raw)
    }

    /// Makes the provider treat the processor as `architecture`, for saved
    /// states it can't tell on its own.
    pub fn force_architecture(&self, architecture: Architecture) -> Result<()> {
        // SAFETY: the handle is valid for the lifetime of the borrow.
        unsafe { provider::ForceArchitecture(self.handle(), self.id, architecture.to_raw()) }
    }

    /// The processor's paging mode.
    pub fn paging_mode(&self) -> Result<PagingMode> {
        let mode = out_call!(i32, |mode| provider::GetPagingMode(
            self.handle(),
            self.id,
            &mut mode
        ))
        .map(PagingMode::from_raw)?;
        // The provider says so for a processor that has paging turned off, as
        // in firmware and boot loaders, too.
        if matches!(mode, PagingMode::Bit32 | PagingMode::Pae)
            && !self.state.forced_paging.borrow().contains(&self.id)
        {
            const PAGING: u64 = 1 << 31;
            if self.register(X64Register::Cr0)?.u64() & PAGING == 0 {
                return Ok(PagingMode::NonPaged);
            }
        }
        Ok(mode)
    }

    /// Translates addresses with `mode` instead of the mode that the
    /// processor's state says.
    pub fn force_paging_mode(&self, mode: PagingMode) -> Result<()> {
        // SAFETY: the handle is valid for the lifetime of the borrow.
        unsafe { provider::ForcePagingMode(self.handle(), self.id, mode.to_raw()) }?;
        self.state.forced_paging.borrow_mut().insert(self.id);
        Ok(())
    }

    /// Reads a register. Fails with `E_INVALIDARG` if the processor has another
    /// [architecture](Self::architecture).
    ///
    /// ```no_run
    /// # #[cfg(not(windows))] fn main() {}
    /// # #[cfg(windows)]
    /// # fn main() -> vmsavedstatedump_rs::Result<()> {
    /// use vmsavedstatedump_rs::{SavedState, X64Register};
    ///
    /// let state = SavedState::open_vmrs("vm.vmrs")?;
    /// let rip = state.vp(0).register(X64Register::Rip)?.u64();
    /// println!("RIP = {rip:#x}");
    /// # Ok(())
    /// # }
    /// ```
    pub fn register(&self, register: impl Into<Register>) -> Result<RegisterValue> {
        let register = register.into();
        let value = out_call!(sys::VIRTUAL_PROCESSOR_REGISTER, |value| {
            provider::GetRegisterValue(self.handle(), self.id, register.id(), &mut value)
        })?;
        // SAFETY: the union is 16 plain bytes, all initialized: it started
        // zeroed and the API wrote into it.
        let bytes: [u8; 16] = unsafe { core::mem::transmute(value) };
        // The provider says 0 for a register that the processor doesn't have.
        if bytes == [0; 16] {
            let architecture = self.architecture()?;
            let has_it = match register {
                Register::X64(_) => architecture != Architecture::Arm64,
                Register::Arm64(_) => {
                    !matches!(architecture, Architecture::X86 | Architecture::X64)
                }
            };
            if !has_it {
                return Err(Error::with_detail(
                    codes::E_INVALIDARG,
                    format!("{register:?} isn't a register of {architecture:?}"),
                ));
            }
        }
        Ok(RegisterValue::from_bytes(bytes))
    }

    /// Translates a guest virtual address to a guest physical address, through
    /// the page tables in guest memory and the processor's state. An address
    /// that isn't mapped isn't an error here, unlike in
    /// [`virtual_to_physical`](Self::virtual_to_physical): the result says how
    /// far to go on from there.
    ///
    /// ```no_run
    /// # #[cfg(not(windows))] fn main() {}
    /// # #[cfg(windows)]
    /// # fn main() -> vmsavedstatedump_rs::Result<()> {
    /// use vmsavedstatedump_rs::{SavedState, Translation};
    ///
    /// // Counts the pages that are mapped in the lower half of the addresses.
    /// let state = SavedState::open_vmrs("vm.vmrs")?;
    /// state.set_memory_block_cache_limit(1024)?;
    /// let (mut address, mut pages) = (0u64, 0);
    /// while address < 0x8000_0000_0000 {
    ///     match state.vp(0).translate(address)? {
    ///         Translation::Mapped(_) => {
    ///             pages += 1;
    ///             address += 4096;
    ///         }
    ///         Translation::Unmapped { size } => address = address - address % size + size,
    ///     }
    /// }
    /// println!("{pages} pages");
    /// # Ok(())
    /// # }
    /// ```
    pub fn translate(&self, address: u64) -> Result<Translation> {
        if self.paging_mode()? == PagingMode::NonPaged {
            return Ok(Translation::Mapped(address));
        }
        let mut physical = 0u64;
        let mut unmapped = 0u64;
        // SAFETY: the handle is valid and both out pointers are writable.
        let translated = unsafe {
            provider::GuestVirtualAddressToPhysicalAddress(
                self.handle(),
                self.id,
                address,
                &mut physical,
                &mut unmapped,
            )
        };
        match translated {
            Ok(()) => Ok(Translation::Mapped(physical)),
            Err(error) if error.code() == codes::VM_SAVED_STATE_DUMP_E_VA_NOT_MAPPED => {
                const PAGE: u64 = 4096;
                Ok(Translation::Unmapped {
                    size: unmapped.max(PAGE),
                })
            }
            Err(error) => Err(error),
        }
    }

    /// The guest physical address of a guest virtual address, through the page
    /// tables in guest memory and the processor's state.
    ///
    /// If the address isn't mapped, this fails with
    /// `VM_SAVED_STATE_DUMP_E_VA_NOT_MAPPED`. [`translate`](Self::translate)
    /// says more then.
    pub fn virtual_to_physical(&self, address: u64) -> Result<u64> {
        match self.translate(address)? {
            Translation::Mapped(physical) => Ok(physical),
            Translation::Unmapped { size } => Err(Error::with_detail(
                codes::VM_SAVED_STATE_DUMP_E_VA_NOT_MAPPED,
                format!("{address:#x} is in an unmapped region of {size:#x} bytes"),
            )),
        }
    }

    /// Reads guest memory at a virtual address into all of `buffer`, page by
    /// page. Fails if one of the pages isn't
    /// [mapped](Self::virtual_to_physical) or the saved state doesn't have it.
    pub fn read_virtual(&self, address: u64, buffer: &mut [u8]) -> Result<()> {
        const PAGE: u64 = 4096;
        let mut address = address;
        let mut rest = buffer;
        while !rest.is_empty() {
            let in_page = (PAGE - address % PAGE) as usize;
            let (part, after) = rest.split_at_mut(in_page.min(rest.len()));
            let physical = self.virtual_to_physical(address)?;
            if self.state.read_physical(physical, part)? < part.len() {
                return Err(Error::with_detail(
                    codes::ERROR_HANDLE_EOF,
                    format!("{address:#x} is at {physical:#x}, past the end of the memory"),
                ));
            }
            address = address.wrapping_add(part.len() as u64);
            rest = after;
        }
        Ok(())
    }

    /// Whether the processor was running kernel code.
    pub fn in_kernel_space(&self) -> Result<bool> {
        out_call!(i32, |kernel| provider::InKernelSpace(
            self.handle(),
            self.id,
            &mut kernel
        ))
        .map(|kernel| kernel != 0)
    }

    /// The Virtual Trust Levels enabled on the processor. One that
    /// [`force_active_vtl`](Self::force_active_vtl) was called with counts as
    /// enabled from then on.
    pub fn enabled_vtls(&self) -> Result<VtlSet> {
        out_call!(u32, |bits| provider::GetEnabledVirtualTrustLevels(
            self.handle(),
            self.id,
            &mut bits
        ))
        .map(VtlSet::from_bits)
    }

    /// The Virtual Trust Level the processor was running in.
    pub fn active_vtl(&self) -> Result<u8> {
        out_call!(u8, |vtl| provider::GetActiveVirtualTrustLevel(
            self.handle(),
            self.id,
            &mut vtl
        ))
    }

    /// Whether the processor's active Virtual Trust Level is enabled. That can
    /// only be false after [`force_active_vtl`](Self::force_active_vtl).
    pub fn is_active_vtl_enabled(&self) -> Result<bool> {
        out_call!(i32, |enabled| provider::IsActiveVirtualTrustLevelEnabled(
            self.handle(),
            self.id,
            &mut enabled
        ))
        .map(|enabled| enabled != 0)
    }

    /// Makes the provider read the processor's state, and translate its
    /// addresses, in `vtl` instead of the level that was active. The levels
    /// share some registers, which can have wrong values then.
    ///
    /// For a level that isn't [enabled](Self::enabled_vtls) this fails with
    /// `VM_SAVED_STATE_DUMP_E_VP_VTL_NOT_ENABLED`, but the processor is in it
    /// all the same, and has no registers there. Force another level to go on.
    pub fn force_active_vtl(&self, vtl: u8) -> Result<()> {
        // SAFETY: the handle is valid for the lifetime of the borrow.
        unsafe { provider::ForceActiveVirtualTrustLevel(self.handle(), self.id, vtl) }
    }

    /// With nested virtualization, whether the processor was in guest mode:
    /// running a guest of the guest's own hypervisor, not the hypervisor.
    pub fn is_nested_guest_mode(&self) -> Result<bool> {
        out_call!(i32, |guest| provider::GetNestedVirtualizationMode(
            self.handle(),
            self.id,
            &mut guest
        ))
        .map(|guest| guest != 0)
    }

    /// For a processor in [nested guest mode](Self::is_nested_guest_mode),
    /// makes the provider read the registers, and translate addresses, as the
    /// guest's own hypervisor would find them after the next exit from its
    /// guest. `false` goes back to the state of that guest. Returns whether
    /// host mode was forced before.
    ///
    /// Only some registers can be read in host mode. Which ones depends on the
    /// processor's vendor.
    pub fn force_nested_host_mode(&self, host_mode: bool) -> Result<bool> {
        out_call!(i32, |old| provider::ForceNestedHostMode(
            self.handle(),
            self.id,
            host_mode.into(),
            &mut old
        ))
        .map(|old| old != 0)
    }

    /// Patches the provider's view of guest memory at a virtual address with
    /// `fix`. All reads show it from then on. The file on disk is not changed.
    pub fn apply_memory_fix(&self, address: u64, fix: &[u8]) -> Result<()> {
        let len = u32::try_from(fix.len()).map_err(|_| {
            Error::with_detail(
                codes::E_INVALIDARG,
                "a memory fix must be smaller than 4 GiB",
            )
        })?;
        // SAFETY: the buffer is readable for the length passed.
        unsafe {
            provider::ApplyGuestMemoryFix(self.handle(), self.id, address, fix.as_ptr().cast(), len)
        }
    }

    /// Looks for loaded PE images in guest virtual memory and calls `found`
    /// for each one, until it returns [`ControlFlow::Break`].
    ///
    /// The scan looks for images that start at an address in `range` or at one
    /// of those in `standalone`. They come in no particular order, and `found`
    /// can run on other threads, one call at a time. The scan reads every page
    /// of the range, which is slow without
    /// [a cache](SavedState::set_memory_block_cache_limit). A panic in `found`
    /// stops it and is resumed once the API returns.
    pub fn scan_for_dos_images(
        &self,
        range: Range<u64>,
        standalone: &[u64],
        mut found: impl FnMut(&DosImage) -> ControlFlow<()> + Send,
    ) -> Result<()> {
        let count = u32::try_from(standalone.len()).map_err(|_| {
            Error::with_detail(codes::E_INVALIDARG, "too many standalone addresses")
        })?;
        let scan = RunningScan::new(Scan {
            found: &mut found,
            range: range.clone(),
            standalone,
            seen: BTreeSet::new(),
            over: false,
            panic: None,
        });
        // SAFETY: the context is a key, not a pointer, and a late call with it
        // is ignored. The callback has the right type, and the address list is
        // readable for `count` items.
        let result = unsafe {
            provider::ScanMemoryForDosImages(
                self.handle(),
                self.id,
                // The scan goes down from the first address to the second.
                range.end,
                range.start,
                scan.key as *mut c_void,
                Some(on_image),
                if standalone.is_empty() {
                    core::ptr::null()
                } else {
                    standalone.as_ptr()
                },
                count,
            )
        };
        if let Some(panic) = scan.end() {
            resume_unwind(panic);
        }
        result
    }

    /// The image of the Windows kernel. [`Symbols::load_module`] loads its
    /// symbols.
    ///
    /// This looks for the image that has the processor's interrupt handlers. It
    /// gives `None` if that isn't a Windows kernel, and also if the processor
    /// ran a program whose address space lacks the kernel. That is how Windows
    /// guards itself on processors with the Meltdown flaw: another one of the
    /// guest's processors may find it.
    ///
    /// [`Symbols::load_module`]: crate::Symbols::load_module
    pub fn windows_kernel(&self) -> Result<Option<DosImage>> {
        /// More than the size of a kernel.
        const DISTANCE: u64 = 64 << 20;

        let Some(handler) = self.interrupt_handler()? else {
            return Ok(None);
        };
        let mut kernel = None;
        let range = handler.saturating_sub(DISTANCE)..handler;
        self.scan_for_dos_images(range, &[], |image| {
            if handler.wrapping_sub(image.base_address) < image.size.into() {
                kernel = Some(image.clone());
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        })?;
        // Such as `ntkrnlmp` and `ntoskrnl`. Other images with handlers are the
        // boot loader, and the secure kernel in Virtual Trust Level 1.
        Ok(kernel.filter(|image| image.pdb_name.starts_with("nt")))
    }

    /// The address of an interrupt handler, or `None` if there is no mapped
    /// table of them.
    fn interrupt_handler(&self) -> Result<Option<u64>> {
        /// Of `EFER`: the processor is in long mode, also while it runs 32-bit
        /// code.
        const LONG_MODE: u64 = 1 << 10;

        if self.architecture()? == Architecture::Arm64 {
            return Ok(Some(self.register(Arm64Register::VbarEl1)?.u64()));
        }
        let table = self.register(X64Register::Idtr)?.table().base;
        let long_mode = self.register(X64Register::Efer)?.u64() & LONG_MODE != 0;
        let mut entry = [0u8; 16];
        let len = if long_mode { 16 } else { 8 };
        match self.read_virtual(table, &mut entry[..len]) {
            Ok(()) => {}
            Err(error) if error.code() == codes::VM_SAVED_STATE_DUMP_E_VA_NOT_MAPPED => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        }
        // The address is in three parts, around a selector and flags.
        let [low, _, _, middle, high, higher, ..] = core::array::from_fn::<u64, 8, _>(|n| {
            u16::from_le_bytes([entry[2 * n], entry[2 * n + 1]]).into()
        });
        Ok(Some(low | middle << 16 | high << 32 | higher << 48))
    }

    /// Every PE image that [`scan_for_dos_images`](Self::scan_for_dos_images)
    /// finds in `range`, by address.
    pub fn dos_images(&self, range: Range<u64>) -> Result<Vec<DosImage>> {
        let mut images = Vec::new();
        self.scan_for_dos_images(range, &[], |image| {
            images.push(image.clone());
            ControlFlow::Continue(())
        })?;
        images.sort_by_key(|image| image.base_address);
        Ok(images)
    }
}

fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What [`Vp::scan_for_dos_images`] shares with its callback.
struct Scan<'a> {
    found: &'a mut (dyn FnMut(&DosImage) -> ControlFlow<()> + Send + 'a),
    range: Range<u64>,
    standalone: &'a [u64],
    /// The images that `found` had already, by address.
    seen: BTreeSet<u64>,
    over: bool,
    panic: Option<Box<dyn Any + Send>>,
}

/// `None` once the scan has returned, as what it borrows may be gone then.
type SharedScan = Arc<Mutex<Option<Scan<'static>>>>;

/// The scans that run. The API gets the key of a scan, not a pointer to it: it
/// calls back from several threads, and nothing says that they are done when
/// it returns.
static SCANS: Mutex<BTreeMap<usize, SharedScan>> = Mutex::new(BTreeMap::new());

/// A scan in [`SCANS`], until this is dropped.
struct RunningScan<'a> {
    key: usize,
    scan: SharedScan,
    borrowed: PhantomData<Scan<'a>>,
}

impl<'a> RunningScan<'a> {
    fn new(scan: Scan<'a>) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        // SAFETY: this only changes the lifetime, and `end` takes the scan away
        // before `'a` ends, at the latest when `self` is dropped.
        let scan = unsafe { core::mem::transmute::<Scan<'a>, Scan<'static>>(scan) };
        let scan = Arc::new(Mutex::new(Some(scan)));
        let key = NEXT.fetch_add(1, Ordering::Relaxed);
        lock(&SCANS).insert(key, Arc::clone(&scan));
        Self {
            key,
            scan,
            borrowed: PhantomData,
        }
    }

    /// Takes the scan away from the callback. Waits for a call that is running.
    /// Returns what the callback panicked with, if it did.
    fn end(&self) -> Option<Box<dyn Any + Send>> {
        lock(&SCANS).remove(&self.key);
        lock(&self.scan).take()?.panic
    }
}

impl Drop for RunningScan<'_> {
    fn drop(&mut self) {
        drop(self.end());
    }
}

/// What the callback of a scan returns.
const GO_ON: windows_sys::core::BOOL = 0;
const STOP: windows_sys::core::BOOL = 1;

/// The callback of [`Vp::scan_for_dos_images`]. `context` is the key of a scan
/// in [`SCANS`].
unsafe extern "system" fn on_image(
    context: *const c_void,
    info: *const sys::DOS_IMAGE_INFO,
) -> windows_sys::core::BOOL {
    let scan = lock(&SCANS).get(&(context as usize)).cloned();
    let Some(scan) = scan else { return STOP };
    let mut scan = lock(&scan);
    let Some(scan) = scan.as_mut().filter(|scan| !scan.over) else {
        return STOP;
    };
    if info.is_null() {
        return GO_ON;
    }
    // SAFETY: the API passes a valid image description.
    let info = unsafe { &*info };
    let image = DosImage {
        // SAFETY: the name is null or NUL-terminated.
        pdb_name: unsafe { from_c_str(info.PdbName) },
        base_address: info.ImageBaseAddress,
        size: info.ImageSize,
        timestamp: info.Timestamp,
    };
    // The API reports some twice, and one that starts where the range ends.
    let base = image.base_address;
    let wanted = scan.range.contains(&base) || scan.standalone.contains(&base);
    if !wanted || !scan.seen.insert(base) {
        return GO_ON;
    }
    match catch_unwind(AssertUnwindSafe(|| (scan.found)(&image))) {
        Ok(ControlFlow::Continue(())) => return GO_ON,
        Ok(ControlFlow::Break(())) => {}
        Err(panic) => scan.panic = Some(panic),
    }
    scan.over = true;
    STOP
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_call_of_a_scan_finds_nothing() {
        let mut images = Vec::new();
        let mut found = |image: &DosImage| {
            images.push(image.base_address);
            ControlFlow::Continue(())
        };
        let scan = RunningScan::new(Scan {
            found: &mut found,
            range: 0..100,
            standalone: &[200],
            seen: BTreeSet::new(),
            over: false,
            panic: None,
        });
        let key = scan.key;
        let call = |address| {
            let info = sys::DOS_IMAGE_INFO {
                PdbName: core::ptr::null(),
                ImageBaseAddress: address,
                ImageSize: 1,
                Timestamp: 2,
            };
            // SAFETY: the description lives longer than the call.
            unsafe { on_image(key as *const c_void, &info) }
        };
        for address in [10, 10, 100, 200] {
            assert_eq!(call(address), GO_ON);
        }
        assert!(scan.end().is_none());
        assert_eq!(call(20), STOP);
        drop(scan);
        assert_eq!(call(30), STOP);
        assert_eq!(images, [10, 200]);
    }

    #[test]
    fn reads_go_on_until_a_part_is_short() {
        let mut buffer = [0u8; 10];
        let read = read_parts(5, &mut buffer, |start, part, len| {
            assert_eq!((start, len), (5, 10));
            part[..7].fill(1);
            Ok(7)
        });
        assert_eq!(read.unwrap(), 7);
        assert_eq!(buffer, [1, 1, 1, 1, 1, 1, 1, 0, 0, 0]);
        assert_eq!(read_parts(0, &mut [], |_, _, _| unreachable!()).unwrap(), 0);
    }
}
