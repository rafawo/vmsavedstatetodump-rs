// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! The saved state file and its virtual processors.

use core::ffi::{CStr, c_void};
use core::ops::{ControlFlow, Range};
use std::any::Any;
use std::ffi::CString;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};

use windows_sys::Win32::System::Hypervisor as sys;
use winerror_rs::{Error, HResult, Result, codes};
use winutils_rs::mem::LocalMem;
use winutils_rs::wide;

use crate::registers::{Arm64Register, Register, RegisterValue, X64Register};
use crate::types::{Architecture, DosImage, GuestOs, MemoryChunk, PagingMode, VtlSet};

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

/// Encodes a path for a `PCWSTR` argument.
pub(crate) fn wide_path(path: &Path) -> Result<Vec<u16>> {
    let wide = wide::os_to_wide(path.as_os_str());
    if wide[..wide.len() - 1].contains(&0) {
        return Err(Error::with_detail(
            codes::E_INVALIDARG,
            format!("the path {} contains a NUL character", path.display()),
        ));
    }
    Ok(wide)
}

/// Encodes text for a `PCWSTR` argument.
pub(crate) fn wide_str(text: &str) -> Result<Vec<u16>> {
    if text.contains('\0') {
        return Err(Error::with_detail(
            codes::E_INVALIDARG,
            format!("{text:?} contains a NUL character"),
        ));
    }
    Ok(wide::to_wide(text))
}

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

/// A buffer length for the API, which takes 32-bit sizes. Larger buffers are
/// filled up to 4 GiB less one byte.
fn buffer_len(buffer: &[u8]) -> u32 {
    u32::try_from(buffer.len()).unwrap_or(u32::MAX)
}

/// The files that make up a virtual machine's saved state.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SavedStateFiles {
    /// A single `.vmrs` file, used since Windows 10 version 1607.
    Vmrs(PathBuf),
    /// A `.bin` memory file and a `.vsv` device state file, used before.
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
    let vm_name = wide_str(vm_name)?;
    let checkpoint = checkpoint.map(wide_str).transpose()?;
    let mut bin = LocalMem::<u16>::null();
    let mut vsv = LocalMem::<u16>::null();
    let mut vmrs = LocalMem::<u16>::null();
    // SAFETY: the strings are NUL-terminated and outlive the call; the out
    // pointers receive LocalAlloc'd strings that the LocalMem owners free.
    HResult(unsafe {
        sys::LocateSavedStateFiles(
            vm_name.as_ptr(),
            checkpoint
                .as_ref()
                .map_or(core::ptr::null(), |name| name.as_ptr()),
            bin.as_out_ptr(),
            vsv.as_out_ptr(),
            vmrs.as_out_ptr(),
        )
    })
    .ok()?;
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
    let vmrs = wide_path(vmrs.as_ref())?;
    // SAFETY: the path is NUL-terminated and outlives the call.
    HResult(unsafe { sys::ApplyPendingSavedStateFileReplayLog(vmrs.as_ptr()) }).ok()
}

/// An open saved state, released on drop.
///
/// Reads go through `&self`. The type is [`Send`] but not [`Sync`]: the
/// provider keeps per-handle caches, so use one `SavedState` per thread.
#[derive(Debug)]
pub struct SavedState {
    handle: *mut c_void,
}

// SAFETY: the handle is not tied to the thread that opened it.
unsafe impl Send for SavedState {}

impl Drop for SavedState {
    fn drop(&mut self) {
        // SAFETY: the handle is valid and released exactly once. Nothing can
        // be done about a failure here.
        unsafe { sys::ReleaseSavedStateFiles(self.handle) };
    }
}

macro_rules! out_call {
    ($ty:ty, |$out:ident| $call:expr) => {{
        let mut $out: $ty = Default::default();
        // SAFETY: the handle is valid for the lifetime of the borrow, and the
        // out pointer is a valid, writable local.
        HResult(unsafe { $call }).ok().map(|()| $out)
    }};
}
pub(crate) use out_call;

impl SavedState {
    /// Opens a `.vmrs` saved state file.
    pub fn open_vmrs(vmrs: impl AsRef<Path>) -> Result<Self> {
        let vmrs = wide_path(vmrs.as_ref())?;
        let mut handle = core::ptr::null_mut();
        // SAFETY: the path is NUL-terminated and outlives the call.
        HResult(unsafe { sys::LoadSavedStateFile(vmrs.as_ptr(), &mut handle) }).ok()?;
        Ok(Self { handle })
    }

    /// Opens a saved state stored as a `.bin` and a `.vsv` file.
    pub fn open_bin_vsv(bin: impl AsRef<Path>, vsv: impl AsRef<Path>) -> Result<Self> {
        let bin = wide_path(bin.as_ref())?;
        let vsv = wide_path(vsv.as_ref())?;
        let mut handle = core::ptr::null_mut();
        // SAFETY: the paths are NUL-terminated and outlive the call.
        HResult(unsafe { sys::LoadSavedStateFiles(bin.as_ptr(), vsv.as_ptr(), &mut handle) })
            .ok()?;
        Ok(Self { handle })
    }

    pub(crate) fn raw(&self) -> *mut c_void {
        self.handle
    }

    /// The number of virtual processors.
    pub fn vp_count(&self) -> Result<u32> {
        out_call!(u32, |count| sys::GetVpCount(self.handle, &mut count))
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
    /// number of bytes read.
    pub fn read_physical(&self, address: u64, buffer: &mut [u8]) -> Result<usize> {
        let mut read = 0u32;
        // SAFETY: the buffer is writable for the length passed.
        HResult(unsafe {
            sys::ReadGuestPhysicalAddress(
                self.handle,
                address,
                buffer.as_mut_ptr().cast(),
                buffer_len(buffer),
                &mut read,
            )
        })
        .ok()?;
        Ok(read as usize)
    }

    /// The layout of guest physical memory: which page ranges the saved state
    /// holds.
    pub fn memory_chunks(&self) -> Result<MemoryChunks> {
        let mut page_size = 0u64;
        let mut count = 0u64;
        // SAFETY: a null chunk buffer asks only for the count and page size.
        let first = HResult(unsafe {
            sys::GetGuestPhysicalMemoryChunks(
                self.handle,
                &mut page_size,
                core::ptr::null_mut(),
                &mut count,
            )
        });
        if count == 0 {
            first.ok()?;
            return Ok(MemoryChunks {
                page_size,
                chunks: Vec::new(),
            });
        }
        let len = usize::try_from(count).map_err(|_| Error::new(codes::E_OUTOFMEMORY))?;
        let mut raw = vec![sys::GPA_MEMORY_CHUNK::default(); len];
        // SAFETY: the buffer holds `count` chunks.
        HResult(unsafe {
            sys::GetGuestPhysicalMemoryChunks(
                self.handle,
                &mut page_size,
                raw.as_mut_ptr(),
                &mut count,
            )
        })
        .ok()?;
        raw.truncate(usize::try_from(count).unwrap_or(len));
        let chunks = raw
            .into_iter()
            .map(|chunk| MemoryChunk {
                start_page: chunk.GuestPhysicalStartPageIndex,
                page_count: chunk.PageCount,
            })
            .collect();
        Ok(MemoryChunks { page_size, chunks })
    }

    /// The size of the guest memory stored in the file, in bytes.
    pub fn raw_memory_size(&self) -> Result<u64> {
        out_call!(u64, |size| sys::GetGuestRawSavedMemorySize(
            self.handle,
            &mut size
        ))
    }

    /// The offset in the stored memory, as [`read_raw`](Self::read_raw) takes
    /// it, of a guest physical address.
    pub fn physical_to_raw_offset(&self, address: u64) -> Result<u64> {
        out_call!(u64, |offset| {
            sys::GuestPhysicalAddressToRawSavedMemoryOffset(self.handle, address, &mut offset)
        })
    }

    /// Reads the stored guest memory as one flat range, whatever the guest's
    /// physical layout, and returns the number of bytes read.
    pub fn read_raw(&self, offset: u64, buffer: &mut [u8]) -> Result<usize> {
        let mut read = 0u32;
        // SAFETY: the buffer is writable for the length passed.
        HResult(unsafe {
            sys::ReadGuestRawSavedMemory(
                self.handle,
                offset,
                buffer.as_mut_ptr().cast(),
                buffer_len(buffer),
                &mut read,
            )
        })
        .ok()?;
        Ok(read as usize)
    }

    /// The Virtual Trust Levels the guest enabled.
    pub fn guest_enabled_vtls(&self) -> Result<VtlSet> {
        out_call!(u32, |bits| sys::GetGuestEnabledVirtualTrustLevels(
            self.handle,
            &mut bits
        ))
        .map(VtlSet::from_bits)
    }

    /// The operating system the guest reported for a Virtual Trust Level.
    pub fn guest_os(&self, vtl: u8) -> Result<GuestOs> {
        out_call!(sys::GUEST_OS_INFO, |info| sys::GetGuestOsInfo(
            self.handle,
            vtl,
            &mut info
        ))
        // SAFETY: every bit pattern is a valid u64.
        .map(|info| GuestOs::from_raw(unsafe { info.AsUINT64 }))
    }

    /// Whether the guest ran its own hypervisor (nested virtualization).
    pub fn is_nested_virtualization_enabled(&self) -> Result<bool> {
        out_call!(i32, |enabled| sys::IsNestedVirtualizationEnabled(
            self.handle,
            &mut enabled
        ))
        .map(|enabled| enabled != 0)
    }

    /// The most memory, in bytes, the provider keeps cached from the file.
    pub fn memory_block_cache_limit(&self) -> Result<u64> {
        out_call!(u64, |limit| sys::GetMemoryBlockCacheLimit(
            self.handle,
            &mut limit
        ))
    }

    /// Sets the most memory, in bytes, the provider keeps cached from the
    /// file.
    pub fn set_memory_block_cache_limit(&self, limit: u64) -> Result<()> {
        // SAFETY: the handle is valid for the lifetime of self.
        HResult(unsafe { sys::SetMemoryBlockCacheLimit(self.handle, limit) }).ok()
    }
}

/// The guest physical memory layout, from [`SavedState::memory_chunks`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryChunks {
    page_size: u64,
    chunks: Vec<MemoryChunk>,
}

impl MemoryChunks {
    /// The page size the chunks count in, in bytes.
    pub fn page_size(&self) -> u64 {
        self.page_size
    }

    /// The chunks, lowest address first.
    pub fn as_slice(&self) -> &[MemoryChunk] {
        &self.chunks
    }

    /// Iterates over the chunks.
    pub fn iter(&self) -> core::slice::Iter<'_, MemoryChunk> {
        self.chunks.iter()
    }

    /// The number of chunks.
    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    /// Whether there are no chunks.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// The total size of guest memory in the chunks, in bytes.
    pub fn total_size(&self) -> u64 {
        self.chunks
            .iter()
            .map(|chunk| chunk.size(self.page_size))
            .sum()
    }
}

impl IntoIterator for MemoryChunks {
    type Item = MemoryChunk;
    type IntoIter = std::vec::IntoIter<MemoryChunk>;

    fn into_iter(self) -> Self::IntoIter {
        self.chunks.into_iter()
    }
}

impl<'a> IntoIterator for &'a MemoryChunks {
    type Item = &'a MemoryChunk;
    type IntoIter = core::slice::Iter<'a, MemoryChunk>;

    fn into_iter(self) -> Self::IntoIter {
        self.chunks.iter()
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
        out_call!(i32, |arch| sys::GetArchitecture(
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
        HResult(unsafe { sys::ForceArchitecture(self.handle(), self.id, architecture.to_raw()) })
            .ok()
    }

    /// The processor's paging mode.
    pub fn paging_mode(&self) -> Result<PagingMode> {
        out_call!(i32, |mode| sys::GetPagingMode(
            self.handle(),
            self.id,
            &mut mode
        ))
        .map(PagingMode::from_raw)
    }

    /// Makes the provider translate addresses with `mode` instead of the mode
    /// it reads from the processor state.
    pub fn force_paging_mode(&self, mode: PagingMode) -> Result<()> {
        // SAFETY: the handle is valid for the lifetime of the borrow.
        HResult(unsafe { sys::ForcePagingMode(self.handle(), self.id, mode.to_raw()) }).ok()
    }

    /// Reads a register.
    ///
    /// ```no_run
    /// # fn main() -> winerror_rs::Result<()> {
    /// use vmsavedstatedump_rs::{SavedState, X64Register};
    ///
    /// let state = SavedState::open_vmrs("vm.vmrs")?;
    /// let rip = state.vp(0).register(X64Register::Rip)?.u64();
    /// println!("RIP = {rip:#x}");
    /// # Ok(())
    /// # }
    /// ```
    pub fn register(&self, register: impl Into<Register>) -> Result<RegisterValue> {
        let id = register.into().id();
        let value = out_call!(sys::VIRTUAL_PROCESSOR_REGISTER, |value| {
            sys::GetRegisterValue(self.handle(), self.id, id, &mut value)
        })?;
        // SAFETY: the union is 16 plain bytes, all initialized: it started
        // zeroed and the API wrote into it.
        let bytes: [u8; 16] = unsafe { core::mem::transmute(value) };
        Ok(RegisterValue::from_bytes(bytes))
    }

    /// Translates a guest virtual address to a guest physical address, through
    /// the page tables in guest memory and the processor's state.
    ///
    /// When the address is not mapped the error is
    /// `VM_SAVED_STATE_DUMP_E_VA_NOT_MAPPED`, and its detail gives the size of
    /// the unmapped region where the API reports it.
    pub fn virtual_to_physical(&self, address: u64) -> Result<u64> {
        let mut physical = 0u64;
        let mut unmapped = 0u64;
        // SAFETY: the handle is valid and both out pointers are writable.
        let hr = HResult(unsafe {
            sys::GuestVirtualAddressToPhysicalAddress(
                self.handle(),
                self.id,
                address,
                &mut physical,
                &mut unmapped,
            )
        });
        match hr.ok() {
            Ok(()) => Ok(physical),
            Err(error) if unmapped != 0 => Err(error.set_detail(format!(
                "{address:#x} is in an unmapped region of {unmapped:#x} bytes"
            ))),
            Err(error) => Err(error),
        }
    }

    /// Whether the processor was running kernel code.
    pub fn in_kernel_space(&self) -> Result<bool> {
        out_call!(i32, |kernel| sys::InKernelSpace(
            self.handle(),
            self.id,
            &mut kernel
        ))
        .map(|kernel| kernel != 0)
    }

    /// The Virtual Trust Levels enabled on the processor.
    pub fn enabled_vtls(&self) -> Result<VtlSet> {
        out_call!(u32, |bits| sys::GetEnabledVirtualTrustLevels(
            self.handle(),
            self.id,
            &mut bits
        ))
        .map(VtlSet::from_bits)
    }

    /// The Virtual Trust Level the processor was running in.
    pub fn active_vtl(&self) -> Result<u8> {
        out_call!(u8, |vtl| sys::GetActiveVirtualTrustLevel(
            self.handle(),
            self.id,
            &mut vtl
        ))
    }

    /// Whether the processor's active Virtual Trust Level is enabled.
    pub fn is_active_vtl_enabled(&self) -> Result<bool> {
        out_call!(i32, |enabled| sys::IsActiveVirtualTrustLevelEnabled(
            self.handle(),
            self.id,
            &mut enabled
        ))
        .map(|enabled| enabled != 0)
    }

    /// Makes the provider read the processor's state, and translate its
    /// addresses, in `vtl` instead of the level that was active.
    pub fn force_active_vtl(&self, vtl: u8) -> Result<()> {
        // SAFETY: the handle is valid for the lifetime of the borrow.
        HResult(unsafe { sys::ForceActiveVirtualTrustLevel(self.handle(), self.id, vtl) }).ok()
    }

    /// With nested virtualization, whether the processor was in host mode:
    /// running the guest's own hypervisor rather than one of its guests.
    pub fn is_nested_host_mode(&self) -> Result<bool> {
        out_call!(i32, |host| sys::GetNestedVirtualizationMode(
            self.handle(),
            self.id,
            &mut host
        ))
        .map(|host| host != 0)
    }

    /// With nested virtualization, makes the provider read the processor's
    /// host mode (`true`) or guest mode (`false`) state. Returns the mode that
    /// was in effect before.
    pub fn force_nested_host_mode(&self, host_mode: bool) -> Result<bool> {
        out_call!(i32, |old| sys::ForceNestedHostMode(
            self.handle(),
            self.id,
            host_mode.into(),
            &mut old
        ))
        .map(|old| old != 0)
    }

    /// Patches the provider's view of guest memory at a virtual address with
    /// `fix`. The file on disk is not changed.
    pub fn apply_memory_fix(&self, address: u64, fix: &[u8]) -> Result<()> {
        let len = u32::try_from(fix.len()).map_err(|_| {
            Error::with_detail(
                codes::E_INVALIDARG,
                "a memory fix must be smaller than 4 GiB",
            )
        })?;
        // SAFETY: the buffer is readable for the length passed.
        HResult(unsafe {
            sys::ApplyGuestMemoryFix(self.handle(), self.id, address, fix.as_ptr().cast(), len)
        })
        .ok()
    }

    /// Scans a range of guest virtual memory for loaded PE images and calls
    /// `found` for each one, until it returns [`ControlFlow::Break`].
    ///
    /// `standalone` lists more addresses to check on their own, outside
    /// `range`. A panic in `found` stops the scan and is resumed once the API
    /// returns.
    pub fn scan_for_dos_images(
        &self,
        range: Range<u64>,
        standalone: &[u64],
        mut found: impl FnMut(&DosImage) -> ControlFlow<()>,
    ) -> Result<()> {
        struct Context<'f> {
            found: &'f mut dyn FnMut(&DosImage) -> ControlFlow<()>,
            panic: Option<Box<dyn Any + Send>>,
        }

        unsafe extern "system" fn trampoline(
            context: *const c_void,
            info: *const sys::DOS_IMAGE_INFO,
        ) -> windows_sys::core::BOOL {
            // SAFETY: the context is the `Context` passed below, which the API
            // hands back on the calling thread while the scan runs.
            let context = unsafe { &mut *(context as *mut Context<'_>) };
            if context.panic.is_some() || info.is_null() {
                return 0;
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
            match catch_unwind(AssertUnwindSafe(|| (context.found)(&image))) {
                Ok(ControlFlow::Continue(())) => 1,
                Ok(ControlFlow::Break(())) => 0,
                Err(panic) => {
                    context.panic = Some(panic);
                    0
                }
            }
        }

        let count = u32::try_from(standalone.len()).map_err(|_| {
            Error::with_detail(codes::E_INVALIDARG, "too many standalone addresses")
        })?;
        let mut context = Context {
            found: &mut found,
            panic: None,
        };
        // SAFETY: the context outlives the call, the trampoline matches the
        // callback type, and the address list is readable for `count` items.
        let hr = HResult(unsafe {
            sys::ScanMemoryForDosImages(
                self.handle(),
                self.id,
                range.start,
                range.end,
                (&raw mut context).cast(),
                Some(trampoline),
                if standalone.is_empty() {
                    core::ptr::null()
                } else {
                    standalone.as_ptr()
                },
                count,
            )
        });
        if let Some(panic) = context.panic {
            resume_unwind(panic);
        }
        hr.ok()
    }

    /// Every PE image the scan of [`scan_for_dos_images`](Self::scan_for_dos_images)
    /// finds in `range`.
    pub fn dos_images(&self, range: Range<u64>) -> Result<Vec<DosImage>> {
        let mut images = Vec::new();
        self.scan_for_dos_images(range, &[], |image| {
            images.push(image.clone());
            ControlFlow::Continue(())
        })?;
        Ok(images)
    }
}
