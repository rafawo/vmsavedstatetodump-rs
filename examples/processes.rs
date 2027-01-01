// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! Lists the processes of a Windows guest from its saved state, the way a
//! debugger does it:
//!
//! ```text
//! cargo run --example processes -- "C:\VMs\test\Virtual Machines\vm.vmrs"
//! ```
//!
//! The guest's kernel keeps its processes in a linked list that starts at
//! `PsActiveProcessHead`. Its symbols, which come from Microsoft's symbol
//! server, tell where that is and what a process looks like.

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use vmsavedstatedump_rs::SavedState;

    let file = std::env::args_os().nth(1).ok_or("no file given")?;
    let state = SavedState::open_vmrs(file)?;
    state.set_memory_block_cache_limit(256)?;
    // A processor that was running a program may not see the kernel.
    let mut found = None;
    for vp in state.vps()? {
        if let Some(kernel) = vp.windows_kernel()? {
            found = Some((vp, kernel));
            break;
        }
    }
    let (vp, kernel) = found.ok_or("the guest isn't Windows")?;
    println!("{} at {:#x}", kernel.pdb_name, kernel.base_address);

    let symbols = state.load_symbols(None)?;
    symbols.load_module(&format!("{}.exe", kernel.pdb_name), "nt", &kernel)?;
    let offset = |field| {
        let offset = symbols.field_offset(vp.id(), "nt!_EPROCESS", field)?;
        Ok::<u64, Box<dyn std::error::Error>>(offset.ok_or(field)?.into())
    };
    let id = offset("UniqueProcessId")?;
    let name = offset("ImageFileName")?;
    let links = offset("ActiveProcessLinks")?;
    let read_u64 = |address| {
        let mut value = [0u8; 8];
        vp.read_virtual(address, &mut value)?;
        Ok::<u64, vmsavedstatedump_rs::Error>(u64::from_le_bytes(value))
    };

    let list = symbols
        .global_variable(vp.id(), "nt!PsActiveProcessHead")?
        .ok_or("no list of processes")?
        .address;
    let mut link = read_u64(list)?;
    while link != list {
        let process = link - links;
        let mut file = [0u8; 15];
        vp.read_virtual(process + name, &mut file)?;
        let file = String::from_utf8_lossy(&file);
        println!(
            "{:>6} {}",
            read_u64(process + id)?,
            file.trim_end_matches('\0')
        );
        link = read_u64(link)?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("this needs Windows");
}
