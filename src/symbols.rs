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
use std::os::windows::io::RawHandle;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

use windows_sys::Win32::System::Hypervisor as sys;
use winerror_rs::{Error, HResult, Result, codes};
use winutils_rs::mem::LocalMem;

use crate::saved_state::{SavedState, c_str, from_c_str, out_call, take_local_string, wide_str};
use crate::types::{GlobalVariable, Module};

/// The function [`Symbols::set_debug_callback`] installed.
static DEBUG_CALLBACK: Mutex<Option<fn(&str)>> = Mutex::new(None);

unsafe extern "system" fn debug_trampoline(message: windows_sys::core::PCSTR) {
    let callback = *DEBUG_CALLBACK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if let Some(callback) = callback {
        // SAFETY: the API passes null or a NUL-terminated message.
        let message = unsafe { from_c_str(message) };
        // A panic must not unwind into the provider; it is dropped here.
        let _ = catch_unwind(AssertUnwindSafe(|| callback(&message)));
    }
}

impl SavedState {
    /// Loads the guest's kernel symbols, which the other symbol functions
    /// need. They are unloaded when the returned [`Symbols`] drops.
    ///
    /// `search_path` is a symbol path in the debugger's syntax, such as
    /// `srv*C:\symbols*https://msdl.microsoft.com/download/symbols`. Without
    /// one, the provider uses `_NT_SYMBOL_PATH` or its default. `force` asks
    /// the provider to load symbols even when they don't match the image
    /// exactly.
    ///
    /// Symbol loading usually downloads from a symbol server, so it can take a
    /// while on first use.
    pub fn load_symbols(&self, search_path: Option<&str>, force: bool) -> Result<Symbols<'_>> {
        let search_path = search_path.map(wide_str).transpose()?;
        // SAFETY: the handle is valid and the path is null or NUL-terminated.
        HResult(unsafe {
            sys::LoadSavedStateSymbolProvider(
                self.raw(),
                search_path
                    .as_ref()
                    .map_or(core::ptr::null(), |path| path.as_ptr()),
                force.into(),
            )
        })
        .ok()?;
        Ok(Symbols { state: self })
    }
}

/// The guest symbols of a [`SavedState`], unloaded on drop. From
/// [`SavedState::load_symbols`].
///
/// Each lookup takes the index of the virtual processor whose context it runs
/// in, which decides the address space and the Virtual Trust Level.
#[derive(Debug)]
pub struct Symbols<'a> {
    state: &'a SavedState,
}

impl Drop for Symbols<'_> {
    fn drop(&mut self) {
        // SAFETY: the provider was loaded by `load_symbols` and is released
        // once.
        unsafe { sys::ReleaseSavedStateSymbolProvider(self.state.raw()) };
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

    /// The DbgHelp process handle the provider uses, for calling DbgHelp's
    /// `Sym*` functions directly. It stays owned by the provider: don't close
    /// it, and don't use it after `self` drops.
    pub fn dbghelp_handle(&self) -> RawHandle {
        // SAFETY: the handle is valid for the lifetime of self.
        unsafe { sys::GetSavedStateSymbolProviderHandle(self.handle()) }
    }

    /// Loads the symbols of a module other than the kernel, such as a driver
    /// found with [`Vp::dos_images`](crate::Vp::dos_images).
    ///
    /// `image_name` is the image's file name, `module_name` the name lookups
    /// use for it (as in `module!symbol`). The timestamp, when known, lets the
    /// provider find the exact image on a symbol server.
    pub fn load_module(
        &self,
        image_name: &str,
        module_name: &str,
        base_address: u64,
        size: u32,
        timestamp: Option<u32>,
    ) -> Result<()> {
        let image_name = c_str(image_name)?;
        let module_name = c_str(module_name)?;
        // SAFETY: the handle is valid and the strings are NUL-terminated.
        HResult(unsafe {
            match timestamp {
                Some(timestamp) => sys::LoadSavedStateModuleSymbolsEx(
                    self.handle(),
                    image_name.as_ptr().cast(),
                    timestamp,
                    module_name.as_ptr().cast(),
                    base_address,
                    size,
                ),
                None => sys::LoadSavedStateModuleSymbols(
                    self.handle(),
                    image_name.as_ptr().cast(),
                    module_name.as_ptr().cast(),
                    base_address,
                    size,
                ),
            }
        })
        .ok()
    }

    /// The size in bytes of a type, such as `nt!_EPROCESS`.
    pub fn type_size(&self, vp: u32, type_name: &str) -> Result<u32> {
        let type_name = c_str(type_name)?;
        out_call!(u32, |size| sys::GetSavedStateSymbolTypeSize(
            self.handle(),
            vp,
            type_name.as_ptr().cast(),
            &mut size
        ))
    }

    /// The offset of a field in a type, or `None` if the type has no such
    /// field.
    pub fn field_offset(&self, vp: u32, type_name: &str, field_name: &str) -> Result<Option<u32>> {
        let type_name = c_str(type_name)?;
        let field_name = wide_str(field_name)?;
        let mut offset = 0u32;
        let mut found = 0;
        // SAFETY: the handle is valid, the strings are NUL-terminated, and the
        // out pointers are writable.
        HResult(unsafe {
            sys::FindSavedStateSymbolFieldInType(
                self.handle(),
                vp,
                type_name.as_ptr().cast(),
                field_name.as_ptr(),
                &mut offset,
                &mut found,
            )
        })
        .ok()?;
        Ok((found != 0).then_some(offset))
    }

    /// A description of every field in a type, as the provider formats it.
    pub fn type_fields(&self, vp: u32, type_name: &str) -> Result<String> {
        let type_name = c_str(type_name)?;
        let mut fields = LocalMem::<u16>::null();
        // SAFETY: the handle is valid, the name is NUL-terminated, and the out
        // pointer receives a LocalAlloc'd string that `fields` frees.
        HResult(unsafe {
            sys::GetSavedStateSymbolFieldInfo(
                self.handle(),
                vp,
                type_name.as_ptr().cast(),
                fields.as_out_ptr(),
            )
        })
        .ok()?;
        Ok(take_local_string(&fields))
    }

    /// Where a global variable, such as `nt!KiProcessorBlock`, lives.
    pub fn global_variable(&self, vp: u32, name: &str) -> Result<GlobalVariable> {
        let name = c_str(name)?;
        let mut variable = GlobalVariable::default();
        // SAFETY: the handle is valid, the name is NUL-terminated, and the out
        // pointers are writable.
        HResult(unsafe {
            sys::ResolveSavedStateGlobalVariableAddress(
                self.handle(),
                vp,
                name.as_ptr().cast(),
                &mut variable.address,
                &mut variable.size,
            )
        })
        .ok()?;
        Ok(variable)
    }

    /// Reads a global variable into `buffer`, which should be as large as the
    /// variable (see [`global_variable`](Self::global_variable)).
    pub fn read_global_variable(&self, vp: u32, name: &str, buffer: &mut [u8]) -> Result<()> {
        let name = c_str(name)?;
        let len = u32::try_from(buffer.len()).map_err(|_| {
            Error::with_detail(codes::E_INVALIDARG, "the buffer must be smaller than 4 GiB")
        })?;
        // SAFETY: the handle is valid, the name is NUL-terminated, and the
        // buffer is writable for the length passed.
        HResult(unsafe {
            sys::ReadSavedStateGlobalVariable(
                self.handle(),
                vp,
                name.as_ptr().cast(),
                buffer.as_mut_ptr().cast(),
                len,
            )
        })
        .ok()
    }

    /// Unwinds up to `frame_count` frames of the processor's call stack and
    /// returns them as text, one frame per line.
    ///
    /// `modules` lists user mode images to resolve frames in, besides the
    /// kernel and the modules loaded with [`load_module`](Self::load_module).
    pub fn unwind_call_stack(
        &self,
        vp: u32,
        modules: &[Module],
        frame_count: u32,
    ) -> Result<String> {
        let names = modules
            .iter()
            .map(|module| {
                Ok((
                    c_str(&module.process_image_name)?,
                    c_str(&module.image.pdb_name)?,
                ))
            })
            .collect::<Result<Vec<(CString, CString)>>>()?;
        let raw: Vec<sys::MODULE_INFO> = modules
            .iter()
            .zip(&names)
            .map(|(module, (process, pdb))| sys::MODULE_INFO {
                ProcessImageName: process.as_ptr().cast(),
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
        // SAFETY: the handle is valid; the module list and the strings it
        // points to outlive the call; the out pointer receives a LocalAlloc'd
        // string that `stack` frees.
        HResult(unsafe {
            sys::CallStackUnwind(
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
        })
        .ok()?;
        Ok(take_local_string(&stack))
    }

    /// Sends the provider's diagnostic messages about symbol loading to
    /// `callback`, or stops sending them with `None`.
    ///
    /// The API keeps one callback per saved state with no context pointer, so
    /// this crate keeps a single function for the whole process: the latest
    /// call wins for every [`Symbols`] that has one set. A panic in the
    /// callback is caught and dropped.
    pub fn set_debug_callback(&self, callback: Option<fn(&str)>) -> Result<()> {
        *DEBUG_CALLBACK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = callback;
        let trampoline: sys::GUEST_SYMBOLS_PROVIDER_DEBUG_INFO_CALLBACK =
            callback.map(|_| debug_trampoline as unsafe extern "system" fn(_));
        // SAFETY: the handle is valid, and the trampoline matches the callback
        // type and lives for the whole program.
        HResult(unsafe {
            sys::SetSavedStateSymbolProviderDebugInfoCallback(self.handle(), trampoline)
        })
        .ok()
    }
}
