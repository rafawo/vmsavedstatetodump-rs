// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! Guest symbols: global variables, type layouts and call stacks.

use core::ffi::c_void;
use std::ffi::CString;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard};

use windows_sys::Win32::System::Diagnostics::Debug::{
    SYMOPT_IGNORE_CVREC, SymGetOptions, SymSetOptions,
};
use windows_sys::Win32::System::Hypervisor as sys;
use windows_sys::Win32::System::Threading::{
    CreateMutexA, INFINITE, ReleaseMutex, WaitForSingleObject,
};
use winerror_rs::{Error, Result, codes};
use winutils_rs::library::Library;
use winutils_rs::mem::LocalMem;
use winutils_rs::wide;

use crate::provider;
use crate::saved_state::{SavedState, c_str, from_c_str, out_call, take_local_string};
use crate::types::{DosImage, GlobalVariable, Module, TypeField};

/// Every call that uses DbgHelp holds this: only one thread at a time may use
/// DbgHelp, whichever saved states they work with.
pub(crate) struct DbgHelp {
    /// The saved state that has symbols, by its handle. DbgHelp has a single
    /// session in the provider, so the modules of several would mix.
    owner: MutexGuard<'static, Option<usize>>,
    _others: Option<RustBacktraceMutex>,
}

pub(crate) fn dbghelp() -> DbgHelp {
    static OWNER: Mutex<Option<usize>> = Mutex::new(None);
    DbgHelp {
        owner: OWNER.lock().unwrap_or_else(|poison| poison.into_inner()),
        _others: RustBacktraceMutex::lock(),
    }
}

impl DbgHelp {
    /// Has DbgHelp never open the path that an image has for its symbol file.
    /// The guest decides what's there.
    ///
    /// The provider must have loaded its symbol part already: that sets DbgHelp's
    /// options too.
    fn ignore_paths_of_images(&self) -> Result<()> {
        type GetOptions = unsafe extern "system" fn() -> u32;
        type SetOptions = unsafe extern "system" fn(u32) -> u32;
        // This only checks the types. To call these would make the DLL an import
        // of the program, which has to start without it.
        const _: (GetOptions, SetOptions) = (SymGetOptions, SymSetOptions);
        // SAFETY: the provider uses this DLL, so it's loaded already, and stays so.
        let library = unsafe { Library::load("dbghelp.dll") }?;
        // SAFETY: the types are those of the functions, and nobody else uses
        // DbgHelp now.
        unsafe {
            let options = library.symbol::<GetOptions>("SymGetOptions")?();
            library.symbol::<SetOptions>("SymSetOptions")?(options | SYMOPT_IGNORE_CVREC);
        }
        Ok(())
    }

    /// Unloads the symbols of `state`.
    pub(crate) fn release(mut self, state: *mut c_void) {
        // SAFETY: the provider was loaded by `load_symbols` for this state,
        // which still exists. Nothing can be done about a failure here.
        let _ = unsafe { provider::ReleaseSavedStateSymbolProvider(state) };
        *self.owner = None;
        *debug_callback() = None;
    }
}

/// The mutex that the standard library holds while it uses DbgHelp to print a
/// backtrace. The `backtrace` crate has made its name for that purpose, so that
/// other users of DbgHelp in the same program can take it too.
struct RustBacktraceMutex(OwnedHandle);

impl RustBacktraceMutex {
    fn lock() -> Option<Self> {
        let name = format!("Local\\RustBacktraceMutex{:08X}", std::process::id());
        let name = CString::new(name).ok()?;
        // SAFETY: the name is NUL-terminated, and the handle is a new one.
        let mutex = unsafe {
            let mutex = CreateMutexA(core::ptr::null(), 0, name.as_ptr().cast());
            if mutex.is_null() {
                return None;
            }
            OwnedHandle::from_raw_handle(mutex)
        };
        // SAFETY: the handle is valid.
        unsafe { WaitForSingleObject(mutex.as_raw_handle(), INFINITE) };
        Some(Self(mutex))
    }
}

impl Drop for RustBacktraceMutex {
    fn drop(&mut self) {
        // SAFETY: `lock` took the mutex on this thread: the guard that has it
        // isn't `Send`.
        unsafe { ReleaseMutex(self.0.as_raw_handle()) };
    }
}

type DebugCallback = Arc<dyn Fn(&str) + Send + Sync>;

/// The function that [`Symbols::set_debug_callback`] installed.
fn debug_callback() -> MutexGuard<'static, Option<DebugCallback>> {
    static CALLBACK: Mutex<Option<DebugCallback>> = Mutex::new(None);
    CALLBACK.lock().unwrap_or_else(|poison| poison.into_inner())
}

unsafe extern "system" fn debug_trampoline(message: windows_sys::core::PCSTR) {
    let callback = debug_callback().clone();
    if let Some(callback) = callback {
        // SAFETY: the API passes null or a NUL-terminated message.
        let message = unsafe { from_c_str(message) };
        // A panic must not unwind into the provider; it is dropped here.
        let _ = catch_unwind(AssertUnwindSafe(|| callback(&message)));
    }
}

impl SavedState {
    /// Starts looking up symbols of the guest. None are loaded yet:
    /// [`Symbols::load_module`] does that, for the kernel too.
    ///
    /// ```no_run
    /// # #[cfg(windows)]
    /// # fn main() -> vmsavedstatedump_rs::Result<()> {
    /// use vmsavedstatedump_rs::SavedState;
    ///
    /// let state = SavedState::open_vmrs("vm.vmrs")?;
    /// let kernel = state.vp(0).windows_kernel()?.expect("a Windows guest");
    /// let symbols = state.load_symbols(None)?;
    /// symbols.load_module("ntkrnlmp.exe", "nt", &kernel)?;
    /// println!("{:?}", symbols.type_fields(0, "nt!_EPROCESS")?);
    /// # Ok(())
    /// # }
    /// # #[cfg(not(windows))] fn main() {}
    /// ```
    ///
    /// Only one [`Symbols`] can exist at a time in a program, because the
    /// provider mixes the symbols of all saved states. While there is one, this
    /// fails with `ERROR_BUSY`, also for the same saved state.
    ///
    /// # Where symbols come from
    ///
    /// `search_path` says where to look for symbol files first, in the syntax
    /// of Windows's debuggers, such as
    /// `srv*C:\symbols*https://msdl.microsoft.com/download/symbols`. The
    /// variable `_NT_SYMBOL_PATH` isn't used.
    ///
    /// What isn't there comes from Microsoft's symbol server, and is kept in the
    /// folder `sym` next to the program. That can't be turned off, and it uses
    /// plain HTTP: someone on the network can see which images the guest has,
    /// and answer with a file of their own. A `search_path` that has all symbols
    /// avoids it.
    ///
    /// Servers need `symsrv.dll`. Windows Server 2025 has one. Otherwise put the
    /// one of the SDK's Debugging Tools next to the program, with the
    /// `dbghelp.dll` from there.
    ///
    /// # Guests that aren't trusted
    ///
    /// An image says where its symbol file was on the computer that built it, and
    /// DbgHelp would look there last. In a guest that someone has taken over, that
    /// can be any path, such as one on a server of theirs, which Windows would sign
    /// in to. So this sets DbgHelp's option `SYMOPT_IGNORE_CVREC`, for the whole
    /// program, and only the file's name counts. To find the symbols of images of
    /// your own, add their folder to `search_path`, or clear the option in
    /// [`with_dbghelp`](Symbols::with_dbghelp).
    ///
    /// DbgHelp isn't made for images that are there to do harm. For one, it reads
    /// past the end of its memory if the name of the symbol file has no end. So
    /// look at such a guest in a process that has nothing to lose.
    pub fn load_symbols(&self, search_path: Option<&str>) -> Result<Symbols<'_>> {
        let search_path = search_path.map(wide::argument).transpose()?;
        let mut dbghelp = dbghelp();
        if dbghelp.owner.is_some() {
            return Err(Error::with_detail(
                codes::ERROR_BUSY,
                "only one saved state can have symbols at a time, and only one `Symbols`",
            ));
        }
        // SAFETY: the handle is valid and the path is null or NUL-terminated.
        unsafe {
            provider::LoadSavedStateSymbolProvider(
                self.raw(),
                search_path
                    .as_ref()
                    .map_or(core::ptr::null(), |path| path.as_ptr()),
                0,
            )
        }?;
        *dbghelp.owner = Some(self.raw() as usize);
        self.symbols.set(true);
        let symbols = Symbols { state: self };
        let result = dbghelp.ignore_paths_of_images();
        // Dropping the symbols takes it again.
        drop(dbghelp);
        result.map(|()| symbols)
    }
}

/// The guest symbols of a [`SavedState`], from [`SavedState::load_symbols`].
/// Dropping this unloads them.
///
/// Names have the module in front, as in `nt!NtBuildNumber`, where `nt` is the
/// name that [`load_module`](Self::load_module) got. Each lookup takes the
/// index of the virtual processor whose context it runs in, which decides the
/// address space and the Virtual Trust Level.
#[derive(Debug)]
pub struct Symbols<'a> {
    state: &'a SavedState,
}

impl Drop for Symbols<'_> {
    fn drop(&mut self) {
        self.state.symbols.set(false);
        dbghelp().release(self.state.raw());
    }
}

impl<'a> Symbols<'a> {
    fn handle(&self) -> *mut c_void {
        self.state.raw()
    }

    /// The saved state the symbols belong to.
    pub fn saved_state(&self) -> &'a SavedState {
        self.state
    }

    /// Calls `f` with the process handle that the provider uses with DbgHelp,
    /// for DbgHelp's `Sym*` functions.
    ///
    /// DbgHelp can't be used by two threads at once. While `f` runs, this crate
    /// doesn't use it, nor does the standard library for backtraces. `f` must
    /// not call anything of this crate that uses symbols, which would wait for
    /// it. The provider owns the handle: don't close it, and don't use it after
    /// `f`.
    pub fn with_dbghelp<R>(&self, f: impl FnOnce(RawHandle) -> R) -> Result<R> {
        let _dbghelp = dbghelp();
        // SAFETY: the handle is valid for the lifetime of self.
        let handle = unsafe { provider::GetSavedStateSymbolProviderHandle(self.handle()) }?;
        Ok(f(handle))
    }

    /// Sends the provider's messages about loading modules to `callback`. They
    /// tell why symbols can't be found. This replaces the callback of an earlier
    /// call, and ends when the symbols are dropped.
    ///
    /// A panic in the callback is caught and dropped. The callback must not use
    /// symbols itself, which would wait for the call that it's in.
    pub fn set_debug_callback(
        &self,
        callback: impl Fn(&str) + Send + Sync + 'static,
    ) -> Result<()> {
        let _dbghelp = dbghelp();
        *debug_callback() = Some(Arc::new(callback));
        // SAFETY: the handle is valid, and the trampoline matches the callback
        // type and lives for the whole program.
        unsafe {
            provider::SetSavedStateSymbolProviderDebugInfoCallback(
                self.handle(),
                Some(debug_trampoline),
            )
        }
    }

    /// Loads the symbols of an image, such as the kernel, which
    /// [`Vp::windows_kernel`](crate::Vp::windows_kernel) finds, or a driver
    /// that [`Vp::dos_images`](crate::Vp::dos_images) does.
    ///
    /// `file_name` is the name of the image's file with its extension, such as
    /// `ntkrnlmp.exe`, and `module_name` the one that lookups have for it, such
    /// as `nt`. The image in the guest's memory tells which symbols belong to
    /// it. They can take a while to download the first time.
    ///
    /// This succeeds without symbols too, and then lookups only find what the
    /// image exports. [`set_debug_callback`](Self::set_debug_callback) tells where
    /// they were looked for.
    ///
    /// An image that's loaded already keeps its module name, and this does
    /// nothing. To start over, drop the `Symbols` and load them again.
    pub fn load_module(&self, file_name: &str, module_name: &str, image: &DosImage) -> Result<()> {
        let file_name = c_str(file_name)?;
        let module_name = c_str(module_name)?;
        let _dbghelp = dbghelp();
        // SAFETY: the handle is valid and the strings are NUL-terminated.
        unsafe {
            provider::LoadSavedStateModuleSymbols(
                self.handle(),
                file_name.as_ptr().cast(),
                module_name.as_ptr().cast(),
                image.base_address,
                image.size,
            )
        }
    }

    /// Like [`load_module`](Self::load_module), but also gets the image's file
    /// from the symbol server, which knows it by its name, timestamp and size.
    /// The file says which symbols belong to it if the guest's memory lacks the
    /// part that does.
    pub fn load_module_with_file(
        &self,
        file_name: &str,
        module_name: &str,
        image: &DosImage,
    ) -> Result<()> {
        let file_name = c_str(file_name)?;
        let module_name = c_str(module_name)?;
        let _dbghelp = dbghelp();
        // SAFETY: the handle is valid and the strings are NUL-terminated.
        unsafe {
            provider::LoadSavedStateModuleSymbolsEx(
                self.handle(),
                file_name.as_ptr().cast(),
                image.timestamp,
                module_name.as_ptr().cast(),
                image.base_address,
                image.size,
            )
        }
    }

    /// The size in bytes of a type, such as `nt!_EPROCESS`, or `None` if there
    /// is no such type.
    pub fn type_size(&self, vp: u32, type_name: &str) -> Result<Option<u32>> {
        let type_name = c_str(type_name)?;
        let _dbghelp = dbghelp();
        let size = out_call!(u32, |size| provider::GetSavedStateSymbolTypeSize(
            self.handle(),
            vp,
            type_name.as_ptr().cast(),
            &mut size
        ))?;
        Ok((size != 0).then_some(size))
    }

    /// The offset of a field in a type, in bytes, or `None` if the type has no
    /// such field.
    pub fn field_offset(&self, vp: u32, type_name: &str, field_name: &str) -> Result<Option<u32>> {
        // FindSavedStateSymbolFieldInType would be the function for this, but
        // it says 0 for every field (in the SDK for Windows build 26100).
        let fields = self.type_fields(vp, type_name)?.unwrap_or_default();
        let field = fields.into_iter().find(|field| field.name == field_name);
        Ok(field.map(|field| field.offset))
    }

    /// Every field of a type, by their offsets, or `None` if there is no such
    /// type.
    pub fn type_fields(&self, vp: u32, type_name: &str) -> Result<Option<Vec<TypeField>>> {
        let fields = self.fields(vp, type_name)?;
        // The provider has no fields for a type that it doesn't know.
        if fields.is_empty() && self.type_size(vp, type_name)?.is_none() {
            return Ok(None);
        }
        Ok(Some(fields))
    }

    fn fields(&self, vp: u32, type_name: &str) -> Result<Vec<TypeField>> {
        let type_name = c_str(type_name)?;
        let mut fields = LocalMem::<u16>::null();
        let _dbghelp = dbghelp();
        // SAFETY: the handle is valid, the name is NUL-terminated, and the out
        // pointer receives a LocalAlloc'd string that `fields` frees.
        unsafe {
            provider::GetSavedStateSymbolFieldInfo(
                self.handle(),
                vp,
                type_name.as_ptr().cast(),
                fields.as_out_ptr(),
            )
        }?;
        let fields = take_local_string(&fields);
        TypeField::from_json(&fields).ok_or_else(|| {
            Error::with_detail(
                codes::ERROR_INVALID_DATA,
                format!("not a description of fields: {fields}"),
            )
        })
    }

    /// Where a global variable, such as `nt!PsActiveProcessHead`, is, or `None`
    /// if there is no such variable.
    pub fn global_variable(&self, vp: u32, name: &str) -> Result<Option<GlobalVariable>> {
        let name = c_str(name)?;
        let (mut address, mut size) = (0, 0);
        let _dbghelp = dbghelp();
        // SAFETY: the handle is valid, the name is NUL-terminated, and the out
        // pointers are writable.
        unsafe {
            provider::ResolveSavedStateGlobalVariableAddress(
                self.handle(),
                vp,
                name.as_ptr().cast(),
                &mut address,
                &mut size,
            )
        }?;
        Ok((address != 0).then_some(GlobalVariable {
            address,
            size: (size != 0).then_some(size),
        }))
    }

    /// Reads a global variable into all of `buffer`. Fails with
    /// `ERROR_NOT_FOUND` if there is no such variable.
    pub fn read_global_variable(&self, vp: u32, name: &str, buffer: &mut [u8]) -> Result<()> {
        let name = c_str(name)?;
        let len = u32::try_from(buffer.len()).map_err(|_| {
            Error::with_detail(codes::E_INVALIDARG, "the buffer must be smaller than 4 GiB")
        })?;
        let _dbghelp = dbghelp();
        // SAFETY: the handle is valid, the name is NUL-terminated, and the
        // buffer is writable for the length passed.
        unsafe {
            provider::ReadSavedStateGlobalVariable(
                self.handle(),
                vp,
                name.as_ptr().cast(),
                buffer.as_mut_ptr().cast(),
                len,
            )
        }
    }

    /// The processor's call stack as text: a line of headings, and then up to
    /// `frame_count` lines with the stack pointer, the return address and the
    /// call site of a frame, such as `ntkrnlmp!KiIdleLoop+0x54`.
    ///
    /// This needs the symbols of the images that the calls go through. It loads
    /// those in `modules`, which stay loaded, besides the ones that
    /// [`load_module`](Self::load_module) did. Without any it fails.
    ///
    /// Behind a call from an image that isn't among them, such as a driver, the
    /// rest of the stack can be wrong or missing, and this can fail with
    /// `ERROR_INVALID_ADDRESS`.
    pub fn unwind_call_stack(
        &self,
        vp: u32,
        modules: &[Module],
        frame_count: u32,
    ) -> Result<String> {
        let names = modules
            .iter()
            .map(|module| Ok((c_str(&module.name)?, c_str(&module.image.pdb_name)?)))
            .collect::<Result<Vec<(CString, CString)>>>()?;
        let raw: Vec<sys::MODULE_INFO> = modules
            .iter()
            .zip(&names)
            .map(|(module, (name, pdb))| sys::MODULE_INFO {
                ProcessImageName: name.as_ptr().cast(),
                Image: sys::DOS_IMAGE_INFO {
                    PdbName: pdb.as_ptr().cast(),
                    ImageBaseAddress: module.image.base_address,
                    ImageSize: module.image.size,
                    Timestamp: module.image.timestamp,
                },
            })
            .collect();
        let count = u32::try_from(raw.len())
            .map_err(|_| Error::with_detail(codes::E_INVALIDARG, "too many modules"))?;
        let mut stack = LocalMem::<u16>::null();
        let _dbghelp = dbghelp();
        // SAFETY: the handle is valid; the module list and the strings it
        // points to outlive the call; the out pointer receives a LocalAlloc'd
        // string that `stack` frees.
        unsafe {
            provider::CallStackUnwind(
                self.handle(),
                vp,
                if raw.is_empty() {
                    core::ptr::null()
                } else {
                    raw.as_ptr()
                },
                count,
                frame_count,
                stack.as_out_ptr(),
            )
        }?;
        Ok(take_local_string(&stack))
    }
}
