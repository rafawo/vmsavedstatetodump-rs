// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! Starts a Windows VM and saves its state to a file:
//!
//! ```text
//! cargo run --manifest-path tests/guest/Cargo.toml -- C:\guest.vmrs
//! ```
//!
//! The VM is the one that Nano Server's image has for its containers. This
//! needs Hyper-V and an administrator, and leaves the image and the VM's disk
//! in a folder next to the file.

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::time::Duration;

    use hcs_rs::layers::LayerStore;
    use hcs_rs::storage::create_utility_vm_scratch;
    use hcs_rs::utility_vm::UtilityVm;

    let state = std::env::args_os().nth(1).ok_or("no file given")?;
    let state = std::path::absolute(state)?;
    let folder = state.with_extension("vm");
    let store = LayerStore::open(&folder.join("layers"))?;
    let image = store.pull("mcr.microsoft.com/windows/nanoserver:ltsc2025")?;
    let files = image.layer.utility_vm().ok_or("the image has no VM")?;
    let scratch = folder.join("scratch.vhdx");
    create_utility_vm_scratch(&scratch, &files)?;

    // With more than about 3.5 GiB, the guest's memory has a gap.
    let vm = UtilityVm::windows("saved-windows-guest", &files, &scratch)
        .memory_mb(5 * 1024)
        .savable()
        .create()?;
    vm.start()?;
    // A new guest is busy for a moment, and the call stacks of an idle one are
    // simpler.
    std::thread::sleep(Duration::from_secs(10));
    vm.save(&state)?;
    vm.close()?;
    let size = std::fs::metadata(&state)?.len();
    println!("saved {size} bytes to {}", state.display());
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("this needs Windows");
}
