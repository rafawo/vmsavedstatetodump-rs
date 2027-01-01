// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! The DLL with the saved state API, which is loaded when it's first needed.
//!
//! It comes with the Windows SDK and not with Windows, so programs have to
//! start without it. A function that an older version of it lacks only fails
//! when it's called.

use core::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_INITIALIZED, ERROR_MOD_NOT_FOUND, ERROR_SUCCESS, HANDLE,
};
use windows_sys::Win32::System::Hypervisor as sys;
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY, RegGetValueW,
};
use windows_sys::core::{BOOL, HRESULT, PCSTR, PCWSTR, PWSTR};
use winerror_rs::{Error, HResult, Result, codes};
use winutils_rs::library::Library;
use winutils_rs::wide;

const NAME: &str = "vmsavedstatedumpprovider.dll";

/// The one that this program uses. It stays loaded.
static PROVIDER: OnceLock<Library> = OnceLock::new();

/// Picks the `vmsavedstatedumpprovider.dll` that this program uses, by its
/// absolute path. It must be from the Windows SDK for Windows 11, 10.0.22000,
/// or a newer one.
///
/// Without this, the crate loads one when it first needs it: from the folder of
/// the program or one on `PATH`, or else from the newest Windows SDK on the
/// computer. A program keeps the same DLL until it ends, so this fails once
/// there is one.
///
/// # Safety
///
/// Loading a DLL runs its code. The file must be Microsoft's.
pub unsafe fn load_provider(dll: impl AsRef<Path>) -> Result<()> {
    let dll = dll.as_ref();
    // Windows would look for it in several folders, the current one included.
    if !dll.is_absolute() {
        return Err(Error::with_detail(
            codes::E_INVALIDARG,
            format!("the path {} isn't absolute", dll.display()),
        ));
    }
    PROVIDER.set(load(dll)?).map_err(|_| {
        Error::with_detail(
            HResult::from_win32(ERROR_ALREADY_INITIALIZED),
            format!("{NAME} is loaded already"),
        )
    })
}

/// Loads a DLL, if it's one that this crate can use.
fn load(dll: &Path) -> Result<Library> {
    let name = dll.to_str().ok_or_else(|| {
        Error::with_detail(
            codes::E_INVALIDARG,
            format!("the path {} isn't Unicode", dll.display()),
        )
    })?;
    let library = Library::load(name)?;
    // Some functions of older SDKs have the same names and other parameters,
    // such as `GetRegisterValue`. This one is new since they changed.
    // SAFETY: this only looks the function up. It isn't called.
    unsafe { library.symbol::<unsafe extern "system" fn()>("GetGuestOsInfo") }.map_err(
        |error| {
            error.set_detail(format!(
                "{} isn't the {NAME} of the Windows SDK 10.0.22000 or a newer one",
                dll.display()
            ))
        },
    )?;
    Ok(library)
}

fn library() -> Result<&'static Library> {
    if let Some(library) = PROVIDER.get() {
        return Ok(library);
    }
    // A failure isn't kept, so that a program can go on with `load_provider`.
    let library = find()?;
    Ok(PROVIDER.get_or_init(|| library))
}

/// The first DLL that this crate can use. Windows would look in the current
/// folder too, which can have a file from anyone in it, such as next to a saved
/// state.
fn find() -> Result<Library> {
    let program = std::env::current_exe().ok();
    let program = program.as_deref().and_then(Path::parent);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dlls = program
        .map(Path::to_owned)
        .into_iter()
        .chain(std::env::split_paths(&path))
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(NAME))
        .filter(|dll| dll.is_file())
        .chain(in_windows_sdk());
    let mut first_error = None;
    for dll in dlls {
        match load(&dll) {
            Ok(library) => return Ok(library),
            Err(error) => first_error = first_error.or(Some(error)),
        }
    }
    Err(first_error.unwrap_or_else(|| {
        Error::with_detail(
            HResult::from_win32(ERROR_MOD_NOT_FOUND),
            format!(
                "{NAME} comes with the Windows SDK, and is neither there, nor next to the program, nor on PATH"
            ),
        )
    }))
}

/// The one of the newest Windows SDK that has it.
fn in_windows_sdk() -> Option<PathBuf> {
    let folder = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    std::fs::read_dir(sdk_root()?.join("bin"))
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let version = version(entry.file_name().to_str()?)?;
            let dll = entry.path().join(folder).join(NAME);
            dll.is_file().then_some((version, dll))
        })
        .max()
        .map(|(_, dll)| dll)
}

/// The numbers of a version such as `10.0.26100.0`.
fn version(name: &str) -> Option<Vec<u32>> {
    name.split('.').map(|part| part.parse().ok()).collect()
}

/// Where the Windows SDKs are, such as `C:\Program Files (x86)\Windows Kits\10`.
fn sdk_root() -> Option<PathBuf> {
    let key = wide::to_wide(r"SOFTWARE\Microsoft\Windows Kits\Installed Roots");
    let value = wide::to_wide("KitsRoot10");
    let mut path = [0u16; 512];
    let mut bytes = size_of_val(&path) as u32;
    // SAFETY: the names are NUL-terminated, and the buffer is writable for the
    // length passed.
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6432KEY,
            core::ptr::null_mut(),
            path.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    (result == ERROR_SUCCESS).then(|| PathBuf::from(wide::os_from_wide(&path)))
}

/// Declares functions with the parameters of the DLL's exports of the same
/// name, which look the export up when they are first called.
///
/// Each pointer type is checked at compile time against the declaration in
/// windows-sys. That one isn't used for anything else, so that the DLL doesn't
/// become an import of the program.
macro_rules! exports {
    ($(fn $name:ident($($arg:ident: $ty:ty),* $(,)?);)*) => {$(
        #[allow(non_snake_case, clippy::too_many_arguments)]
        pub(crate) unsafe fn $name($($arg: $ty),*) -> Result<()> {
            // SAFETY: the caller upholds the contract of the export.
            let result = unsafe { export!($name($($arg: $ty),*) -> HRESULT) };
            HResult(result).ok()
        }
    )*};
}

/// Calls one export, for `exports`.
macro_rules! export {
    ($name:ident($($arg:ident: $ty:ty),*) -> $result:ty) => {{
        type Export = unsafe extern "system" fn($($ty),*) -> $result;
        const _: Export = sys::$name;
        static EXPORT: OnceLock<Export> = OnceLock::new();
        let export = match EXPORT.get() {
            Some(export) => export,
            None => {
                // SAFETY: the type is the export's, as checked above, and the
                // DLL stays loaded.
                let export = library()?.symbol::<Export>(stringify!($name))?;
                EXPORT.get_or_init(|| export)
            }
        };
        export($($arg),*)
    }};
}

exports! {
    fn ApplyGuestMemoryFix(
        state: *mut c_void,
        vp: u32,
        address: u64,
        fix: *const c_void,
        size: u32,
    );
    fn ApplyPendingSavedStateFileReplayLog(vmrs: PCWSTR);
    fn CallStackUnwind(
        state: *mut c_void,
        vp: u32,
        images: *const sys::MODULE_INFO,
        image_count: u32,
        frame_count: u32,
        stack: *mut PWSTR,
    );
    fn ForceActiveVirtualTrustLevel(state: *mut c_void, vp: u32, vtl: u8);
    fn ForceArchitecture(state: *mut c_void, vp: u32, architecture: sys::VIRTUAL_PROCESSOR_ARCH);
    fn ForceNestedHostMode(state: *mut c_void, vp: u32, host_mode: BOOL, old_mode: *mut BOOL);
    fn ForcePagingMode(state: *mut c_void, vp: u32, mode: sys::PAGING_MODE);
    fn GetActiveVirtualTrustLevel(state: *mut c_void, vp: u32, vtl: *mut u8);
    fn GetArchitecture(state: *mut c_void, vp: u32, architecture: *mut sys::VIRTUAL_PROCESSOR_ARCH);
    fn GetEnabledVirtualTrustLevels(state: *mut c_void, vp: u32, vtls: *mut u32);
    fn GetGuestEnabledVirtualTrustLevels(state: *mut c_void, vtls: *mut u32);
    fn GetGuestOsInfo(state: *mut c_void, vtl: u8, info: *mut sys::GUEST_OS_INFO);
    fn GetGuestPhysicalMemoryChunks(
        state: *mut c_void,
        page_size: *mut u64,
        chunks: *mut sys::GPA_MEMORY_CHUNK,
        count: *mut u64,
    );
    fn GetGuestRawSavedMemorySize(state: *mut c_void, size: *mut u64);
    fn GetMemoryBlockCacheLimit(state: *mut c_void, limit: *mut u64);
    fn GetNestedVirtualizationMode(state: *mut c_void, vp: u32, enabled: *mut BOOL);
    fn GetPagingMode(state: *mut c_void, vp: u32, mode: *mut sys::PAGING_MODE);
    fn GetRegisterValue(
        state: *mut c_void,
        vp: u32,
        id: u32,
        value: *mut sys::VIRTUAL_PROCESSOR_REGISTER,
    );
    fn GetSavedStateSymbolFieldInfo(
        state: *mut c_void,
        vp: u32,
        type_name: PCSTR,
        fields: *mut PWSTR,
    );
    fn GetSavedStateSymbolTypeSize(state: *mut c_void, vp: u32, type_name: PCSTR, size: *mut u32);
    fn GetVpCount(state: *mut c_void, count: *mut u32);
    fn GuestPhysicalAddressToRawSavedMemoryOffset(
        state: *mut c_void,
        address: u64,
        offset: *mut u64,
    );
    fn GuestVirtualAddressToPhysicalAddress(
        state: *mut c_void,
        vp: u32,
        address: u64,
        physical: *mut u64,
        unmapped: *mut u64,
    );
    fn InKernelSpace(state: *mut c_void, vp: u32, kernel: *mut BOOL);
    fn IsActiveVirtualTrustLevelEnabled(state: *mut c_void, vp: u32, enabled: *mut BOOL);
    fn IsNestedVirtualizationEnabled(state: *mut c_void, enabled: *mut BOOL);
    fn LoadSavedStateFile(vmrs: PCWSTR, state: *mut *mut c_void);
    fn LoadSavedStateFiles(bin: PCWSTR, vsv: PCWSTR, state: *mut *mut c_void);
    fn LoadSavedStateModuleSymbols(
        state: *mut c_void,
        image_name: PCSTR,
        module_name: PCSTR,
        address: u64,
        size: u32,
    );
    fn LoadSavedStateModuleSymbolsEx(
        state: *mut c_void,
        image_name: PCSTR,
        timestamp: u32,
        module_name: PCSTR,
        address: u64,
        size: u32,
    );
    fn LoadSavedStateSymbolProvider(state: *mut c_void, search_path: PCWSTR, force: BOOL);
    fn LocateSavedStateFiles(
        vm: PCWSTR,
        checkpoint: PCWSTR,
        bin: *mut PWSTR,
        vsv: *mut PWSTR,
        vmrs: *mut PWSTR,
    );
    fn ReadGuestPhysicalAddress(
        state: *mut c_void,
        address: u64,
        buffer: *mut c_void,
        size: u32,
        read: *mut u32,
    );
    fn ReadGuestRawSavedMemory(
        state: *mut c_void,
        offset: u64,
        buffer: *mut c_void,
        size: u32,
        read: *mut u32,
    );
    fn ReadSavedStateGlobalVariable(
        state: *mut c_void,
        vp: u32,
        name: PCSTR,
        buffer: *mut c_void,
        size: u32,
    );
    fn ReleaseSavedStateFiles(state: *mut c_void);
    fn ReleaseSavedStateSymbolProvider(state: *mut c_void);
    fn ResolveSavedStateGlobalVariableAddress(
        state: *mut c_void,
        vp: u32,
        name: PCSTR,
        address: *mut u64,
        size: *mut u32,
    );
    fn ScanMemoryForDosImages(
        state: *mut c_void,
        vp: u32,
        start: u64,
        end: u64,
        context: *mut c_void,
        found: sys::FOUND_IMAGE_CALLBACK,
        standalone: *const u64,
        standalone_count: u32,
    );
    fn SetMemoryBlockCacheLimit(state: *mut c_void, limit: u64);
    fn SetSavedStateSymbolProviderDebugInfoCallback(
        state: *mut c_void,
        callback: sys::GUEST_SYMBOLS_PROVIDER_DEBUG_INFO_CALLBACK,
    );
}

/// The one export that doesn't return an `HRESULT`.
#[allow(non_snake_case)]
pub(crate) unsafe fn GetSavedStateSymbolProviderHandle(state: *mut c_void) -> Result<HANDLE> {
    // SAFETY: the caller upholds the contract of the export.
    Ok(unsafe { export!(GetSavedStateSymbolProviderHandle(state: *mut c_void) -> HANDLE) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(version("10.0.26100.0"), Some(vec![10, 0, 26100, 0]));
        assert!(version("10.0.9200.0") < version("10.0.10240.0"));
        assert_eq!(version("x64"), None);
        assert_eq!(version("10.0.x"), None);
    }
}
