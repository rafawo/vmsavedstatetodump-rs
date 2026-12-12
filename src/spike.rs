//! Step 1 spike (throwaway): the saved state dump provider through
//! windows-sys, with the shared winerror-rs error type.

use std::ffi::c_void;
use std::path::Path;
use std::ptr;
use windows_sys::Win32::System::Hypervisor as sys;
use winerror_rs::{HResult, Result};

#[cfg(windows)]
fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

#[cfg(not(windows))]
fn wide(path: &Path) -> Vec<u16> {
    path.to_string_lossy().encode_utf16().chain(Some(0)).collect()
}

/// A loaded saved state file, released on drop.
pub struct SavedState(*mut c_void);

impl SavedState {
    /// Loads a `.vmrs` file.
    pub fn load_vmrs(path: &Path) -> Result<Self> {
        let path = wide(path);
        let mut handle = ptr::null_mut();
        // SAFETY: the path is NUL-terminated and the out pointer is valid.
        HResult(unsafe { sys::LoadSavedStateFile(path.as_ptr(), &mut handle) }).ok()?;
        Ok(SavedState(handle))
    }

    /// Number of virtual processors.
    pub fn vp_count(&self) -> Result<u32> {
        let mut count = 0;
        // SAFETY: the handle is valid for the lifetime of self.
        HResult(unsafe { sys::GetVpCount(self.0, &mut count) }).ok()?;
        Ok(count)
    }

    /// Architecture of a virtual processor (`Arch_x86`, `Arch_x64`, `Arch_Armv8`).
    pub fn architecture(&self, vp: u32) -> Result<i32> {
        let mut arch = sys::Arch_Unknown;
        // SAFETY: the handle is valid for the lifetime of self.
        HResult(unsafe { sys::GetArchitecture(self.0, vp, &mut arch) }).ok()?;
        Ok(arch)
    }

    /// The low 64 bits of a register, by its `REGISTER_ID`.
    pub fn register(&self, vp: u32, register_id: i32) -> Result<u64> {
        // SAFETY: an all-zero register union is valid.
        let mut value: sys::VIRTUAL_PROCESSOR_REGISTER = unsafe { std::mem::zeroed() };
        // SAFETY: the handle is valid and value is writable.
        HResult(unsafe { sys::GetRegisterValue(self.0, vp, register_id as u32, &mut value) }).ok()?;
        // SAFETY: every arm starts with the register's low bits.
        Ok(unsafe { value.Reg64 })
    }
}

impl Drop for SavedState {
    fn drop(&mut self) {
        // SAFETY: the handle is valid and released exactly once.
        unsafe { sys::ReleaseSavedStateFiles(self.0) };
    }
}
