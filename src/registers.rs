// Copyright (c) 2019-2026 Rafael Alcaraz Mercado. All rights reserved.
// Licensed under the Apache License, Version 2.0
// <LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your option.
// All files in the project carrying such notice may not be copied, modified, or distributed
// except according to those terms.
// THE SOURCE CODE IS AVAILABLE UNDER THE ABOVE CHOSEN LICENSE "AS IS", WITH NO WARRANTIES.

//! Register names and values.
//!
//! The saved state API numbers the registers of every architecture in one
//! list. [`X64Register`] and [`Arm64Register`] split that list by
//! architecture, and [`Register`] holds either one.
//!
//! 32-bit x86 guests use the [`X64Register`] names: `X64Register::Rcx` reads
//! `ECX` in the low 32 bits.

use core::fmt;

/// A register of an x64 or x86 virtual processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
#[non_exhaustive]
pub enum X64Register {
    /// `RAX`.
    Rax = 0,
    /// `RCX`.
    Rcx = 1,
    /// `RDX`.
    Rdx = 2,
    /// `RBX`.
    Rbx = 3,
    /// `RSP`.
    Rsp = 4,
    /// `RBP`.
    Rbp = 5,
    /// `RSI`.
    Rsi = 6,
    /// `RDI`.
    Rdi = 7,
    /// `R8`.
    R8 = 8,
    /// `R9`.
    R9 = 9,
    /// `R10`.
    R10 = 10,
    /// `R11`.
    R11 = 11,
    /// `R12`.
    R12 = 12,
    /// `R13`.
    R13 = 13,
    /// `R14`.
    R14 = 14,
    /// `R15`.
    R15 = 15,
    /// Instruction pointer.
    Rip = 16,
    /// Flags register.
    Rflags = 17,
    /// `XMM0`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm0 = 18,
    /// `XMM1`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm1 = 19,
    /// `XMM2`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm2 = 20,
    /// `XMM3`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm3 = 21,
    /// `XMM4`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm4 = 22,
    /// `XMM5`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm5 = 23,
    /// `XMM6`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm6 = 24,
    /// `XMM7`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm7 = 25,
    /// `XMM8`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm8 = 26,
    /// `XMM9`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm9 = 27,
    /// `XMM10`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm10 = 28,
    /// `XMM11`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm11 = 29,
    /// `XMM12`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm12 = 30,
    /// `XMM13`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm13 = 31,
    /// `XMM14`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm14 = 32,
    /// `XMM15`, 128 bits; read it with [`RegisterValue::u128`].
    Xmm15 = 33,
    /// x87 or MMX register 0, 80 bits in the low bytes.
    FpMmx0 = 34,
    /// x87 or MMX register 1, 80 bits in the low bytes.
    FpMmx1 = 35,
    /// x87 or MMX register 2, 80 bits in the low bytes.
    FpMmx2 = 36,
    /// x87 or MMX register 3, 80 bits in the low bytes.
    FpMmx3 = 37,
    /// x87 or MMX register 4, 80 bits in the low bytes.
    FpMmx4 = 38,
    /// x87 or MMX register 5, 80 bits in the low bytes.
    FpMmx5 = 39,
    /// x87 or MMX register 6, 80 bits in the low bytes.
    FpMmx6 = 40,
    /// x87 or MMX register 7, 80 bits in the low bytes.
    FpMmx7 = 41,
    /// x87 control and status; read it with [`RegisterValue::fp_control_status`].
    FpControlStatus = 42,
    /// SSE control and status; read it with [`RegisterValue::xmm_control_status`].
    XmmControlStatus = 43,
    /// `CR0`.
    Cr0 = 44,
    /// `CR2`.
    Cr2 = 45,
    /// `CR3`.
    Cr3 = 46,
    /// `CR4`.
    Cr4 = 47,
    /// `CR8`.
    Cr8 = 48,
    /// Extended feature enable register.
    Efer = 49,
    /// `DR0`.
    Dr0 = 50,
    /// `DR1`.
    Dr1 = 51,
    /// `DR2`.
    Dr2 = 52,
    /// `DR3`.
    Dr3 = 53,
    /// `DR6`.
    Dr6 = 54,
    /// `DR7`.
    Dr7 = 55,
    /// `ES` segment; read it with [`RegisterValue::segment`].
    Es = 56,
    /// `CS` segment; read it with [`RegisterValue::segment`].
    Cs = 57,
    /// `SS` segment; read it with [`RegisterValue::segment`].
    Ss = 58,
    /// `DS` segment; read it with [`RegisterValue::segment`].
    Ds = 59,
    /// `FS` segment; read it with [`RegisterValue::segment`].
    Fs = 60,
    /// `GS` segment; read it with [`RegisterValue::segment`].
    Gs = 61,
    /// `LDTR` segment; read it with [`RegisterValue::segment`].
    Ldtr = 62,
    /// `TR` segment; read it with [`RegisterValue::segment`].
    Tr = 63,
    /// Interrupt descriptor table register; read it with [`RegisterValue::table`].
    Idtr = 64,
    /// Global descriptor table register; read it with [`RegisterValue::table`].
    Gdtr = 65,
}

impl X64Register {
    /// Every register of this architecture, in the API's order.
    pub const ALL: &[Self] = &[
        X64Register::Rax,
        X64Register::Rcx,
        X64Register::Rdx,
        X64Register::Rbx,
        X64Register::Rsp,
        X64Register::Rbp,
        X64Register::Rsi,
        X64Register::Rdi,
        X64Register::R8,
        X64Register::R9,
        X64Register::R10,
        X64Register::R11,
        X64Register::R12,
        X64Register::R13,
        X64Register::R14,
        X64Register::R15,
        X64Register::Rip,
        X64Register::Rflags,
        X64Register::Xmm0,
        X64Register::Xmm1,
        X64Register::Xmm2,
        X64Register::Xmm3,
        X64Register::Xmm4,
        X64Register::Xmm5,
        X64Register::Xmm6,
        X64Register::Xmm7,
        X64Register::Xmm8,
        X64Register::Xmm9,
        X64Register::Xmm10,
        X64Register::Xmm11,
        X64Register::Xmm12,
        X64Register::Xmm13,
        X64Register::Xmm14,
        X64Register::Xmm15,
        X64Register::FpMmx0,
        X64Register::FpMmx1,
        X64Register::FpMmx2,
        X64Register::FpMmx3,
        X64Register::FpMmx4,
        X64Register::FpMmx5,
        X64Register::FpMmx6,
        X64Register::FpMmx7,
        X64Register::FpControlStatus,
        X64Register::XmmControlStatus,
        X64Register::Cr0,
        X64Register::Cr2,
        X64Register::Cr3,
        X64Register::Cr4,
        X64Register::Cr8,
        X64Register::Efer,
        X64Register::Dr0,
        X64Register::Dr1,
        X64Register::Dr2,
        X64Register::Dr3,
        X64Register::Dr6,
        X64Register::Dr7,
        X64Register::Es,
        X64Register::Cs,
        X64Register::Ss,
        X64Register::Ds,
        X64Register::Fs,
        X64Register::Gs,
        X64Register::Ldtr,
        X64Register::Tr,
        X64Register::Idtr,
        X64Register::Gdtr,
    ];

    /// The register's number in the saved state API.
    pub const fn id(self) -> u32 {
        self as u32
    }
}

impl From<X64Register> for Register {
    fn from(register: X64Register) -> Self {
        Register::X64(register)
    }
}

/// A register of an Arm64 virtual processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
#[non_exhaustive]
pub enum Arm64Register {
    /// General purpose register `X0`.
    X0 = 67,
    /// General purpose register `X1`.
    X1 = 68,
    /// General purpose register `X2`.
    X2 = 69,
    /// General purpose register `X3`.
    X3 = 70,
    /// General purpose register `X4`.
    X4 = 71,
    /// General purpose register `X5`.
    X5 = 72,
    /// General purpose register `X6`.
    X6 = 73,
    /// General purpose register `X7`.
    X7 = 74,
    /// General purpose register `X8`.
    X8 = 75,
    /// General purpose register `X9`.
    X9 = 76,
    /// General purpose register `X10`.
    X10 = 77,
    /// General purpose register `X11`.
    X11 = 78,
    /// General purpose register `X12`.
    X12 = 79,
    /// General purpose register `X13`.
    X13 = 80,
    /// General purpose register `X14`.
    X14 = 81,
    /// General purpose register `X15`.
    X15 = 82,
    /// General purpose register `X16`.
    X16 = 83,
    /// General purpose register `X17`.
    X17 = 84,
    /// General purpose register `X18`.
    X18 = 85,
    /// General purpose register `X19`.
    X19 = 86,
    /// General purpose register `X20`.
    X20 = 87,
    /// General purpose register `X21`.
    X21 = 88,
    /// General purpose register `X22`.
    X22 = 89,
    /// General purpose register `X23`.
    X23 = 90,
    /// General purpose register `X24`.
    X24 = 91,
    /// General purpose register `X25`.
    X25 = 92,
    /// General purpose register `X26`.
    X26 = 93,
    /// General purpose register `X27`.
    X27 = 94,
    /// General purpose register `X28`.
    X28 = 95,
    /// Frame pointer, `X29`.
    Fp = 96,
    /// Link register, `X30`.
    Lr = 97,
    /// Program counter.
    Pc = 98,
    /// `SP_EL0`.
    SpEl0 = 99,
    /// `SP_EL1`.
    SpEl1 = 100,
    /// Current program status register.
    Cpsr = 101,
    /// SIMD register `Q0`, 128 bits; read it with [`RegisterValue::u128`].
    Q0 = 102,
    /// SIMD register `Q1`, 128 bits; read it with [`RegisterValue::u128`].
    Q1 = 103,
    /// SIMD register `Q2`, 128 bits; read it with [`RegisterValue::u128`].
    Q2 = 104,
    /// SIMD register `Q3`, 128 bits; read it with [`RegisterValue::u128`].
    Q3 = 105,
    /// SIMD register `Q4`, 128 bits; read it with [`RegisterValue::u128`].
    Q4 = 106,
    /// SIMD register `Q5`, 128 bits; read it with [`RegisterValue::u128`].
    Q5 = 107,
    /// SIMD register `Q6`, 128 bits; read it with [`RegisterValue::u128`].
    Q6 = 108,
    /// SIMD register `Q7`, 128 bits; read it with [`RegisterValue::u128`].
    Q7 = 109,
    /// SIMD register `Q8`, 128 bits; read it with [`RegisterValue::u128`].
    Q8 = 110,
    /// SIMD register `Q9`, 128 bits; read it with [`RegisterValue::u128`].
    Q9 = 111,
    /// SIMD register `Q10`, 128 bits; read it with [`RegisterValue::u128`].
    Q10 = 112,
    /// SIMD register `Q11`, 128 bits; read it with [`RegisterValue::u128`].
    Q11 = 113,
    /// SIMD register `Q12`, 128 bits; read it with [`RegisterValue::u128`].
    Q12 = 114,
    /// SIMD register `Q13`, 128 bits; read it with [`RegisterValue::u128`].
    Q13 = 115,
    /// SIMD register `Q14`, 128 bits; read it with [`RegisterValue::u128`].
    Q14 = 116,
    /// SIMD register `Q15`, 128 bits; read it with [`RegisterValue::u128`].
    Q15 = 117,
    /// SIMD register `Q16`, 128 bits; read it with [`RegisterValue::u128`].
    Q16 = 118,
    /// SIMD register `Q17`, 128 bits; read it with [`RegisterValue::u128`].
    Q17 = 119,
    /// SIMD register `Q18`, 128 bits; read it with [`RegisterValue::u128`].
    Q18 = 120,
    /// SIMD register `Q19`, 128 bits; read it with [`RegisterValue::u128`].
    Q19 = 121,
    /// SIMD register `Q20`, 128 bits; read it with [`RegisterValue::u128`].
    Q20 = 122,
    /// SIMD register `Q21`, 128 bits; read it with [`RegisterValue::u128`].
    Q21 = 123,
    /// SIMD register `Q22`, 128 bits; read it with [`RegisterValue::u128`].
    Q22 = 124,
    /// SIMD register `Q23`, 128 bits; read it with [`RegisterValue::u128`].
    Q23 = 125,
    /// SIMD register `Q24`, 128 bits; read it with [`RegisterValue::u128`].
    Q24 = 126,
    /// SIMD register `Q25`, 128 bits; read it with [`RegisterValue::u128`].
    Q25 = 127,
    /// SIMD register `Q26`, 128 bits; read it with [`RegisterValue::u128`].
    Q26 = 128,
    /// SIMD register `Q27`, 128 bits; read it with [`RegisterValue::u128`].
    Q27 = 129,
    /// SIMD register `Q28`, 128 bits; read it with [`RegisterValue::u128`].
    Q28 = 130,
    /// SIMD register `Q29`, 128 bits; read it with [`RegisterValue::u128`].
    Q29 = 131,
    /// SIMD register `Q30`, 128 bits; read it with [`RegisterValue::u128`].
    Q30 = 132,
    /// SIMD register `Q31`, 128 bits; read it with [`RegisterValue::u128`].
    Q31 = 133,
    /// Floating-point status register, `FPSR`.
    FpStatus = 134,
    /// Floating-point control register, `FPCR`.
    FpControl = 135,
    /// `ESR_EL1`.
    EsrEl1 = 136,
    /// `SPSR_EL1`.
    SpsrEl1 = 137,
    /// `FAR_EL1`.
    FarEl1 = 138,
    /// `PAR_EL1`.
    ParEl1 = 139,
    /// `ELR_EL1`.
    ElrEl1 = 140,
    /// `TTBR0_EL1`.
    Ttbr0El1 = 141,
    /// `TTBR1_EL1`.
    Ttbr1El1 = 142,
    /// `VBAR_EL1`.
    VbarEl1 = 143,
    /// `SCTLR_EL1`.
    SctlrEl1 = 144,
    /// `ACTLR_EL1`.
    ActlrEl1 = 145,
    /// `TCR_EL1`.
    TcrEl1 = 146,
    /// `MAIR_EL1`.
    MairEl1 = 147,
    /// `AMAIR_EL1`.
    AmairEl1 = 148,
    /// `TPIDR_EL0`.
    TpidrEl0 = 149,
    /// `TPIDRRO_EL0`.
    TpidrroEl0 = 150,
    /// `TPIDR_EL1`.
    TpidrEl1 = 151,
    /// `CONTEXTIDR_EL1`.
    ContextIdrEl1 = 152,
    /// `CPACR_EL1`.
    CpacrEl1 = 153,
    /// `CSSELR_EL1`.
    CsselrEl1 = 154,
    /// `CNTKCTL_EL1`.
    CntkctlEl1 = 155,
    /// `CNTV_CVAL_EL0`.
    CntvCvalEl0 = 156,
    /// `CNTV_CTL_EL0`.
    CntvCtlEl0 = 157,
}

impl Arm64Register {
    /// Every register of this architecture, in the API's order.
    pub const ALL: &[Self] = &[
        Arm64Register::X0,
        Arm64Register::X1,
        Arm64Register::X2,
        Arm64Register::X3,
        Arm64Register::X4,
        Arm64Register::X5,
        Arm64Register::X6,
        Arm64Register::X7,
        Arm64Register::X8,
        Arm64Register::X9,
        Arm64Register::X10,
        Arm64Register::X11,
        Arm64Register::X12,
        Arm64Register::X13,
        Arm64Register::X14,
        Arm64Register::X15,
        Arm64Register::X16,
        Arm64Register::X17,
        Arm64Register::X18,
        Arm64Register::X19,
        Arm64Register::X20,
        Arm64Register::X21,
        Arm64Register::X22,
        Arm64Register::X23,
        Arm64Register::X24,
        Arm64Register::X25,
        Arm64Register::X26,
        Arm64Register::X27,
        Arm64Register::X28,
        Arm64Register::Fp,
        Arm64Register::Lr,
        Arm64Register::Pc,
        Arm64Register::SpEl0,
        Arm64Register::SpEl1,
        Arm64Register::Cpsr,
        Arm64Register::Q0,
        Arm64Register::Q1,
        Arm64Register::Q2,
        Arm64Register::Q3,
        Arm64Register::Q4,
        Arm64Register::Q5,
        Arm64Register::Q6,
        Arm64Register::Q7,
        Arm64Register::Q8,
        Arm64Register::Q9,
        Arm64Register::Q10,
        Arm64Register::Q11,
        Arm64Register::Q12,
        Arm64Register::Q13,
        Arm64Register::Q14,
        Arm64Register::Q15,
        Arm64Register::Q16,
        Arm64Register::Q17,
        Arm64Register::Q18,
        Arm64Register::Q19,
        Arm64Register::Q20,
        Arm64Register::Q21,
        Arm64Register::Q22,
        Arm64Register::Q23,
        Arm64Register::Q24,
        Arm64Register::Q25,
        Arm64Register::Q26,
        Arm64Register::Q27,
        Arm64Register::Q28,
        Arm64Register::Q29,
        Arm64Register::Q30,
        Arm64Register::Q31,
        Arm64Register::FpStatus,
        Arm64Register::FpControl,
        Arm64Register::EsrEl1,
        Arm64Register::SpsrEl1,
        Arm64Register::FarEl1,
        Arm64Register::ParEl1,
        Arm64Register::ElrEl1,
        Arm64Register::Ttbr0El1,
        Arm64Register::Ttbr1El1,
        Arm64Register::VbarEl1,
        Arm64Register::SctlrEl1,
        Arm64Register::ActlrEl1,
        Arm64Register::TcrEl1,
        Arm64Register::MairEl1,
        Arm64Register::AmairEl1,
        Arm64Register::TpidrEl0,
        Arm64Register::TpidrroEl0,
        Arm64Register::TpidrEl1,
        Arm64Register::ContextIdrEl1,
        Arm64Register::CpacrEl1,
        Arm64Register::CsselrEl1,
        Arm64Register::CntkctlEl1,
        Arm64Register::CntvCvalEl0,
        Arm64Register::CntvCtlEl0,
    ];

    /// The register's number in the saved state API.
    pub const fn id(self) -> u32 {
        self as u32
    }
}

impl From<Arm64Register> for Register {
    fn from(register: Arm64Register) -> Self {
        Register::Arm64(register)
    }
}
/// A register of either architecture, as [`Vp::register`](crate::Vp::register) takes it.
///
/// Both register enums convert into it, so `vp.register(X64Register::Rip)`
/// works directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Register {
    /// An x64 or x86 register.
    X64(X64Register),
    /// An Arm64 register.
    Arm64(Arm64Register),
}

impl Register {
    /// The register's number in the saved state API.
    pub const fn id(self) -> u32 {
        match self {
            Register::X64(register) => register.id(),
            Register::Arm64(register) => register.id(),
        }
    }
}

/// The value of a register, up to 128 bits.
///
/// The accessors decode the layout each kind of register uses. Which one fits
/// depends on the register that was read: [`u64`](Self::u64) for general
/// purpose and control registers, [`u128`](Self::u128) for `XMM` and `Q`
/// registers, [`segment`](Self::segment) for segment registers and so on.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct RegisterValue {
    bytes: [u8; 16],
}

impl RegisterValue {
    /// A value from its 16 raw bytes, in the API's little-endian layout.
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self { bytes }
    }

    /// The 16 raw bytes, in the API's little-endian layout.
    pub const fn bytes(&self) -> [u8; 16] {
        self.bytes
    }

    fn u16_at(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.bytes[at], self.bytes[at + 1]])
    }

    fn u32_at(&self, at: usize) -> u32 {
        let mut b = [0; 4];
        b.copy_from_slice(&self.bytes[at..at + 4]);
        u32::from_le_bytes(b)
    }

    fn u64_at(&self, at: usize) -> u64 {
        let mut b = [0; 8];
        b.copy_from_slice(&self.bytes[at..at + 8]);
        u64::from_le_bytes(b)
    }

    /// The low 8 bits.
    pub fn u8(&self) -> u8 {
        self.bytes[0]
    }

    /// The low 16 bits.
    pub fn u16(&self) -> u16 {
        self.u16_at(0)
    }

    /// The low 32 bits, such as an x86 general purpose register.
    pub fn u32(&self) -> u32 {
        self.u32_at(0)
    }

    /// The low 64 bits, such as an x64 general purpose or control register.
    pub fn u64(&self) -> u64 {
        self.u64_at(0)
    }

    /// All 128 bits, such as an `XMM` or `Q` register.
    pub fn u128(&self) -> u128 {
        u128::from_le_bytes(self.bytes)
    }

    /// The value as an x64 segment register (`CS`, `DS`, `TR` and so on).
    pub fn segment(&self) -> Segment {
        Segment {
            base: self.u64_at(0),
            limit: self.u32_at(8),
            selector: self.u16_at(12),
            attributes: self.u16_at(14),
        }
    }

    /// The value as an x64 descriptor table register (`GDTR` or `IDTR`).
    pub fn table(&self) -> DescriptorTable {
        DescriptorTable {
            limit: self.u16_at(0),
            base: self.u64_at(8),
        }
    }

    /// The value as the x87 control and status register.
    pub fn fp_control_status(&self) -> FpControlStatus {
        FpControlStatus {
            control: self.u16_at(0),
            status: self.u16_at(2),
            tag: self.bytes[4],
            last_opcode: self.u16_at(6),
            last_instruction_pointer: self.u64_at(8),
        }
    }

    /// The value as the SSE control and status register.
    pub fn xmm_control_status(&self) -> XmmControlStatus {
        XmmControlStatus {
            last_data_pointer: self.u64_at(0),
            status_control: self.u32_at(8),
            status_control_mask: self.u32_at(12),
        }
    }
}

impl fmt::Debug for RegisterValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RegisterValue({:#034x})", self.u128())
    }
}

/// An x64 segment register.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Segment {
    /// Base address.
    pub base: u64,
    /// Limit.
    pub limit: u32,
    /// Selector.
    pub selector: u16,
    /// Attribute bits: type, S, DPL, P, AVL, L, D/B and G.
    pub attributes: u16,
}

/// An x64 descriptor table register.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct DescriptorTable {
    /// Limit.
    pub limit: u16,
    /// Base address.
    pub base: u64,
}

/// The x87 control and status register.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct FpControlStatus {
    /// Control word.
    pub control: u16,
    /// Status word.
    pub status: u16,
    /// Abridged tag word.
    pub tag: u8,
    /// Opcode of the last x87 instruction.
    pub last_opcode: u16,
    /// Address of the last x87 instruction. In 32-bit mode the low 32 bits are
    /// the offset and the next 16 bits the code segment.
    pub last_instruction_pointer: u64,
}

/// The SSE control and status register.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct XmmControlStatus {
    /// Data address of the last x87 instruction. In 32-bit mode the low 32
    /// bits are the offset and the next 16 bits the data segment.
    pub last_data_pointer: u64,
    /// `MXCSR`.
    pub status_control: u32,
    /// `MXCSR_MASK`.
    pub status_control_mask: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_follow_the_api_numbering() {
        assert_eq!(X64Register::Rax.id(), 0);
        assert_eq!(X64Register::Rcx.id(), 1);
        assert_eq!(X64Register::Gdtr.id(), 65);
        assert_eq!(Arm64Register::X0.id(), 67);
        assert_eq!(Arm64Register::CntvCtlEl0.id(), 157);
        assert_eq!(Register::from(Arm64Register::Pc).id(), 98);
        assert_eq!(X64Register::ALL.len(), 66);
        assert_eq!(Arm64Register::ALL.len(), 91);
        for (i, register) in X64Register::ALL.iter().enumerate() {
            assert_eq!(register.id(), i as u32);
        }
        for (i, register) in Arm64Register::ALL.iter().enumerate() {
            assert_eq!(register.id(), 67 + i as u32);
        }
    }

    #[test]
    fn value_layouts() {
        let mut bytes = [0u8; 16];
        bytes[..8].copy_from_slice(&0x1122_3344_5566_7788u64.to_le_bytes());
        bytes[8..12].copy_from_slice(&0xffffu32.to_le_bytes());
        bytes[12..14].copy_from_slice(&0x10u16.to_le_bytes());
        bytes[14..16].copy_from_slice(&0xa09bu16.to_le_bytes());
        let value = RegisterValue::from_bytes(bytes);
        assert_eq!(value.u64(), 0x1122_3344_5566_7788);
        assert_eq!(value.u32(), 0x5566_7788);
        assert_eq!(value.u16(), 0x7788);
        assert_eq!(value.u8(), 0x88);
        assert_eq!(
            value.segment(),
            Segment {
                base: 0x1122_3344_5566_7788,
                limit: 0xffff,
                selector: 0x10,
                attributes: 0xa09b
            }
        );
        assert_eq!(
            value.table(),
            DescriptorTable {
                limit: 0x7788,
                base: 0xa09b_0010_0000_ffff
            }
        );
        assert_eq!(value.xmm_control_status().status_control, 0xffff);
        assert_eq!(value.fp_control_status().control, 0x7788);
        assert_eq!(value.u128() as u64, value.u64());
    }
}
