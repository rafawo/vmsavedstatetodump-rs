// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! Plain data types the saved state API returns.

/// The architecture of a virtual processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Architecture {
    /// 32-bit x86. Read its registers with [`X64Register`](crate::X64Register).
    X86,
    /// x64.
    X64,
    /// Arm64 (Armv8).
    Arm64,
    /// The API could not tell, or returned a value this crate does not know.
    Unknown,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Architecture {
    pub(crate) const fn from_raw(raw: i32) -> Self {
        match raw {
            1 => Architecture::X86,
            2 => Architecture::X64,
            3 => Architecture::Arm64,
            _ => Architecture::Unknown,
        }
    }

    pub(crate) const fn to_raw(self) -> i32 {
        match self {
            Architecture::X86 => 1,
            Architecture::X64 => 2,
            Architecture::Arm64 => 3,
            Architecture::Unknown => 0,
        }
    }
}

/// The paging mode of a virtual processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PagingMode {
    /// Paging is off: virtual addresses are physical addresses.
    NonPaged,
    /// 32-bit paging, two levels.
    Bit32,
    /// Physical address extension, three levels.
    Pae,
    /// x64 long mode, four or five levels.
    Long,
    /// Armv8 translation tables.
    Armv8,
    /// The API reported no valid mode, or a value this crate does not know.
    Invalid,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl PagingMode {
    pub(crate) const fn from_raw(raw: i32) -> Self {
        match raw {
            1 => PagingMode::NonPaged,
            2 => PagingMode::Bit32,
            3 => PagingMode::Pae,
            4 => PagingMode::Long,
            5 => PagingMode::Armv8,
            _ => PagingMode::Invalid,
        }
    }

    pub(crate) const fn to_raw(self) -> i32 {
        match self {
            PagingMode::NonPaged => 1,
            PagingMode::Bit32 => 2,
            PagingMode::Pae => 3,
            PagingMode::Long => 4,
            PagingMode::Armv8 => 5,
            PagingMode::Invalid => 0,
        }
    }
}

/// A set of Virtual Trust Levels (VTLs), such as the levels a guest enabled.
///
/// VTL 0 is the normal world; VTL 1 runs the secure kernel when virtualization
/// based security is on.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct VtlSet(u32);

impl VtlSet {
    /// A set from its bit mask: bit `n` stands for VTL `n`.
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// The bit mask: bit `n` stands for VTL `n`.
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Whether the set holds `vtl`.
    pub const fn contains(self, vtl: u8) -> bool {
        vtl < 32 && self.0 & (1 << vtl) != 0
    }

    /// Whether the set is empty.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The levels in the set, lowest first.
    pub fn iter(self) -> impl Iterator<Item = u8> {
        (0..32u8).filter(move |&vtl| self.contains(vtl))
    }
}

impl core::fmt::Debug for VtlSet {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

/// A range of guest physical memory present in the saved state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MemoryChunk {
    /// The first guest physical page of the range.
    pub start_page: u64,
    /// The number of pages in the range.
    pub page_count: u64,
}

impl MemoryChunk {
    /// The first guest physical address of the range, for a page size from
    /// [`MemoryChunks::page_size`](crate::MemoryChunks::page_size).
    pub const fn start_address(&self, page_size: u64) -> u64 {
        self.start_page * page_size
    }

    /// The size of the range in bytes, for a page size from
    /// [`MemoryChunks::page_size`](crate::MemoryChunks::page_size).
    pub const fn size(&self, page_size: u64) -> u64 {
        self.page_count * page_size
    }
}

/// A PE image found in guest memory, such as a kernel or driver.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DosImage {
    /// The name of the image's PDB, from its debug directory.
    pub pdb_name: String,
    /// The guest virtual address the image is loaded at.
    pub base_address: u64,
    /// The size of the image in memory, in bytes.
    pub size: u32,
    /// The image's link timestamp.
    pub timestamp: u32,
}

/// An image loaded in a guest process, for
/// [`Symbols::unwind_call_stack`](crate::Symbols::unwind_call_stack).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Module {
    /// The name of the process that loaded the image.
    pub process_image_name: String,
    /// The image.
    pub image: DosImage,
}

/// Where a global variable lives in guest memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GlobalVariable {
    /// Its guest virtual address.
    pub address: u64,
    /// Its size in bytes.
    pub size: u32,
}

/// The operating system a guest reported to the hypervisor.
///
/// Guests write this to the hypervisor's guest OS ID register while they boot,
/// so a guest that never did reports [`GuestOs::Unknown`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GuestOs {
    /// The guest did not report an operating system.
    Unknown,
    /// A closed source operating system, such as Windows.
    ClosedSource {
        /// The vendor.
        vendor: GuestOsVendor,
        /// The operating system, when the vendor is Microsoft.
        os: MicrosoftOs,
        /// Major version.
        major_version: u8,
        /// Minor version.
        minor_version: u8,
        /// Service version, such as a service pack.
        service_version: u8,
        /// Build number.
        build_number: u16,
    },
    /// An open source operating system, such as Linux.
    OpenSource {
        /// The operating system.
        os: OpenSourceOs,
        /// The OS type field, which each operating system defines.
        os_type: u8,
        /// The version, as each operating system encodes it. Linux puts its
        /// kernel version here.
        version: u32,
        /// Build number.
        build_number: u16,
    },
}

impl GuestOs {
    /// Decodes the raw 64-bit guest OS ID.
    pub const fn from_raw(raw: u64) -> Self {
        if raw == 0 {
            GuestOs::Unknown
        } else if raw >> 63 == 0 {
            GuestOs::ClosedSource {
                build_number: raw as u16,
                service_version: (raw >> 16) as u8,
                minor_version: (raw >> 24) as u8,
                major_version: (raw >> 32) as u8,
                os: MicrosoftOs::from_raw((raw >> 40) as u8),
                vendor: GuestOsVendor::from_raw(((raw >> 48) & 0x7fff) as u16),
            }
        } else {
            GuestOs::OpenSource {
                build_number: raw as u16,
                version: (raw >> 16) as u32,
                os: OpenSourceOs::from_raw((raw >> 48) as u8),
                os_type: ((raw >> 56) & 0x7f) as u8,
            }
        }
    }
}

/// The vendor of a closed source guest operating system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GuestOsVendor {
    /// Microsoft.
    Microsoft,
    /// HPE.
    Hpe,
    /// LANCOM.
    Lancom,
    /// Another vendor, by its ID.
    Other(u16),
}

impl GuestOsVendor {
    const fn from_raw(raw: u16) -> Self {
        match raw {
            1 => GuestOsVendor::Microsoft,
            2 => GuestOsVendor::Hpe,
            512 => GuestOsVendor::Lancom,
            other => GuestOsVendor::Other(other),
        }
    }
}

/// A Microsoft guest operating system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MicrosoftOs {
    /// Not set.
    Undefined,
    /// MS-DOS.
    MsDos,
    /// Windows 3.x.
    Windows3x,
    /// Windows 9x.
    Windows9x,
    /// Windows NT and its successors, Windows 10 and 11 included.
    WindowsNt,
    /// Windows CE.
    WindowsCe,
    /// Another operating system, by its ID.
    Other(u8),
}

impl MicrosoftOs {
    const fn from_raw(raw: u8) -> Self {
        match raw {
            0 => MicrosoftOs::Undefined,
            1 => MicrosoftOs::MsDos,
            2 => MicrosoftOs::Windows3x,
            3 => MicrosoftOs::Windows9x,
            4 => MicrosoftOs::WindowsNt,
            5 => MicrosoftOs::WindowsCe,
            other => MicrosoftOs::Other(other),
        }
    }
}

/// An open source guest operating system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpenSourceOs {
    /// Not set.
    Undefined,
    /// Linux.
    Linux,
    /// FreeBSD.
    FreeBsd,
    /// Xen.
    Xen,
    /// Illumos.
    Illumos,
    /// Another operating system, by its ID.
    Other(u8),
}

impl OpenSourceOs {
    const fn from_raw(raw: u8) -> Self {
        match raw {
            0 => OpenSourceOs::Undefined,
            1 => OpenSourceOs::Linux,
            2 => OpenSourceOs::FreeBsd,
            3 => OpenSourceOs::Xen,
            4 => OpenSourceOs::Illumos,
            other => OpenSourceOs::Other(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_values_round_trip() {
        for arch in [
            Architecture::X86,
            Architecture::X64,
            Architecture::Arm64,
            Architecture::Unknown,
        ] {
            assert_eq!(Architecture::from_raw(arch.to_raw()), arch);
        }
        assert_eq!(Architecture::from_raw(42), Architecture::Unknown);
        for mode in [
            PagingMode::NonPaged,
            PagingMode::Bit32,
            PagingMode::Pae,
            PagingMode::Long,
            PagingMode::Armv8,
            PagingMode::Invalid,
        ] {
            assert_eq!(PagingMode::from_raw(mode.to_raw()), mode);
        }
    }

    #[test]
    fn vtl_sets() {
        let set = VtlSet::from_bits(0b11);
        assert!(set.contains(0) && set.contains(1) && !set.contains(2) && !set.contains(40));
        assert_eq!(set.iter().collect::<Vec<_>>(), [0, 1]);
        assert_eq!(format!("{set:?}"), "{0, 1}");
        assert!(VtlSet::default().is_empty());
    }

    #[test]
    fn guest_os_ids() {
        assert_eq!(GuestOs::from_raw(0), GuestOs::Unknown);
        // Windows 10 build 19041 as Hyper-V documents its guest OS ID.
        let windows = (1u64 << 48) | (4 << 40) | (10 << 32) | 19041;
        assert_eq!(
            GuestOs::from_raw(windows),
            GuestOs::ClosedSource {
                vendor: GuestOsVendor::Microsoft,
                os: MicrosoftOs::WindowsNt,
                major_version: 10,
                minor_version: 0,
                service_version: 0,
                build_number: 19041,
            }
        );
        let linux = (1u64 << 63) | (1 << 48) | (0x0005_0f00 << 16);
        assert_eq!(
            GuestOs::from_raw(linux),
            GuestOs::OpenSource {
                os: OpenSourceOs::Linux,
                os_type: 0,
                version: 0x0005_0f00,
                build_number: 0
            }
        );
    }

    #[test]
    fn chunk_addresses() {
        let chunk = MemoryChunk {
            start_page: 2,
            page_count: 3,
        };
        assert_eq!(chunk.start_address(4096), 8192);
        assert_eq!(chunk.size(4096), 12288);
    }
}
