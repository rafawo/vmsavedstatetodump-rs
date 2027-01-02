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
    /// Paging is off, as in firmware and boot loaders of 32 bits: virtual
    /// addresses are physical addresses.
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

/// What [`Vp::translate`](crate::Vp::translate) finds at a guest virtual
/// address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Translation {
    /// The address is mapped to this guest physical address.
    Mapped(u64),
    /// Nothing is mapped there, nor anywhere else in the region around it.
    Unmapped {
        /// The size of that region in bytes. It starts at a multiple of this.
        size: u64,
    },
}

/// A PE image found in guest memory, such as a kernel or driver.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DosImage {
    /// The name of the image's PDB without its extension, such as `ntkrnlmp`
    /// for the Windows kernel. It comes from the guest's memory, where it can be
    /// anything: don't use it as the name of a file if the guest isn't trusted.
    pub pdb_name: String,
    /// The guest virtual address the image is loaded at.
    pub base_address: u64,
    /// The size of the image in memory, in bytes.
    pub size: u32,
    /// The image's link timestamp.
    pub timestamp: u32,
}

/// An image whose symbols
/// [`Symbols::unwind_call_stack`](crate::Symbols::unwind_call_stack) loads.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Module {
    /// The name of the image's file, such as `ntkrnlmp.exe`. The call stack has
    /// it without the extension.
    pub name: String,
    /// The image.
    pub image: DosImage,
}

/// A field of a type of the guest, from
/// [`Symbols::type_fields`](crate::Symbols::type_fields).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct TypeField {
    /// The field's name.
    pub name: String,
    /// Where it starts in the type, in bytes.
    pub offset: u32,
    /// Its size in bytes.
    pub size: u64,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl TypeField {
    /// Reads the fields that the API describes as JSON, and sorts them by offset
    /// and name. `None` if the text isn't as documented.
    pub(crate) fn from_json(text: &str) -> Option<Vec<Self>> {
        let fields: serde_json::Map<_, _> = serde_json::from_str(text).ok()?;
        let mut fields = fields
            .into_iter()
            .map(|(name, field)| {
                Some(Self {
                    name,
                    offset: field["FieldOffset"].as_u64()?.try_into().ok()?,
                    size: field["FieldSize"].as_u64()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        fields.sort_by(|a, b| (a.offset, &a.name).cmp(&(b.offset, &b.name)));
        Some(fields)
    }
}

/// Where a global variable is in the guest's memory, from
/// [`Symbols::global_variable`](crate::Symbols::global_variable).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct GlobalVariable {
    /// Its guest virtual address.
    pub address: u64,
    /// Its size in bytes, if the symbols have it. Microsoft's public ones don't.
    pub size: Option<u32>,
}

/// The operating system a guest reported to the hypervisor.
///
/// Guests write this to the hypervisor's guest OS ID register while they boot,
/// so a guest that never did reports [`GuestOs::Unknown`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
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
        /// The build number that the guest reports. It isn't the one of Windows
        /// in current versions: Windows Server 2025, build 26100, says 10011
        /// here. The kernel's variable `nt!NtBuildNumber` has that one, see
        /// [`Symbols::read_global_variable`](crate::Symbols::read_global_variable).
        build_number: u16,
    },
    /// An open source operating system, such as Linux.
    OpenSource {
        /// The operating system.
        os: OpenSourceOs,
        /// A number that says more about the operating system, such as which
        /// distribution it is. Most leave it 0.
        vendor_specific: u8,
        /// The version, as each operating system encodes it. Linux has the one
        /// of its kernel here: `0x0006_0800` is 6.8.
        version: u32,
        /// The build number. Most leave it 0.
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
                vendor_specific: (raw >> 48) as u8,
                os: OpenSourceOs::from_raw(((raw >> 56) & 0x7f) as u8),
            }
        }
    }
}

/// The vendor of a closed source guest operating system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GuestOsVendor {
    /// Not set.
    Undefined,
    /// Microsoft.
    Microsoft,
    /// HPE.
    Hpe,
    /// LANCOM.
    Lancom,
    /// Another vendor, by its ID. A later version of this crate can have a name
    /// for it.
    Other(u16),
}

impl GuestOsVendor {
    const fn from_raw(raw: u16) -> Self {
        match raw {
            0 => GuestOsVendor::Undefined,
            1 => GuestOsVendor::Microsoft,
            2 => GuestOsVendor::Hpe,
            512 => GuestOsVendor::Lancom,
            other => GuestOsVendor::Other(other),
        }
    }
}

/// A Microsoft guest operating system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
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
    /// Another operating system, by its ID. A later version of this crate can
    /// have a name for it.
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
#[non_exhaustive]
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
    /// Another operating system, by its ID. A later version of this crate can
    /// have a name for it.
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
        // Linux 6.8, as the kernel writes it.
        assert_eq!(
            GuestOs::from_raw(0x8100_0006_0800_0000),
            GuestOs::OpenSource {
                os: OpenSourceOs::Linux,
                vendor_specific: 0,
                version: 0x0006_0800,
                build_number: 0
            }
        );
        assert_eq!(
            GuestOs::from_raw(0x8280_0000_0000_0001),
            GuestOs::OpenSource {
                os: OpenSourceOs::FreeBsd,
                vendor_specific: 0x80,
                version: 0,
                build_number: 1
            }
        );
    }

    #[test]
    fn type_fields() {
        let fields = r#"{
            "Overlay": { "FieldOffset": 8, "FieldSize": 8 },
            "Blink": { "FieldOffset": 8, "FieldSize": 8 },
            "Flink": { "FieldOffset": 0, "FieldSize": 8 }
        }"#;
        let field = |name: &str, offset| TypeField {
            name: name.to_owned(),
            offset,
            size: 8,
        };
        assert_eq!(
            TypeField::from_json(fields).unwrap(),
            [field("Flink", 0), field("Blink", 8), field("Overlay", 8)]
        );
        assert_eq!(TypeField::from_json("{}"), Some(vec![]));
        for other in [
            "",
            "null",
            "[]",
            r#"{ "a": 1 }"#,
            r#"{ "a": { "FieldOffset": 0 } }"#,
            r#"{ "a": { "FieldOffset": 4294967296, "FieldSize": 1 } }"#,
        ] {
            assert_eq!(TypeField::from_json(other), None, "{other}");
        }
    }
}
