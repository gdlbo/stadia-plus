//! Minimal Thumb-1/2 instruction encoder for the two fixed shellcodes.

use std::collections::BTreeMap;

use crate::error::Error;

/// Thumb-1 no-operation instruction (`nop`).
pub const NOP: u16 = 0xbf00;

/// Condition code for the `MI` (negative flag set) branch.
pub const COND_MI: u8 = 0x4;

enum FixupKind {
    CondBranch(u8),
    Branch,
    Adr(u8),
}

struct Fixup {
    offset: usize,
    label: &'static str,
    kind: FixupKind,
}

struct LiteralLoad {
    offset: usize,
    rd: u8,
    value: u32,
}

/// A small Thumb assembler with labels and a single literal pool.
pub struct Assembler {
    base: u32,
    code: Vec<u8>,
    literals: Vec<LiteralLoad>,
    labels: BTreeMap<&'static str, u32>,
    fixups: Vec<Fixup>,
}

impl Assembler {
    /// Create an assembler that lays out code at `base`.
    pub fn new(base: u32) -> Self {
        Self {
            base,
            code: Vec::new(),
            literals: Vec::new(),
            labels: BTreeMap::new(),
            fixups: Vec::new(),
        }
    }

    /// Emit a single 16-bit instruction.
    pub fn emit16(&mut self, instruction: u16) {
        self.code.extend_from_slice(&instruction.to_le_bytes());
    }

    fn emit32(&mut self, first: u16, second: u16) {
        self.emit16(first);
        self.emit16(second);
    }

    /// Bind a label to the current code offset.
    pub fn label(&mut self, name: &'static str) -> Result<(), Error> {
        if self.labels.contains_key(name) {
            return Err(Error::DuplicateLabel(name));
        }
        let offset = u32::try_from(self.code.len()).map_err(|_| Error::AddressOverflow)?;
        self.labels.insert(name, offset);
        Ok(())
    }

    pub(crate) fn dsb_sy(&mut self) {
        self.emit32(0xf3bf, 0x8f4f);
    }

    pub(crate) fn isb_sy(&mut self) {
        self.emit32(0xf3bf, 0x8f6f);
    }

    /// Emit a PC-relative literal load of `value` into `rd`.
    pub fn ldr_literal(&mut self, rd: u8, value: u32) {
        debug_assert!(rd < 16);
        let offset = self.code.len();
        self.emit16(0x4800 | ((rd as u16) << 8));
        self.literals.push(LiteralLoad { offset, rd, value });
    }

    pub(crate) fn ldr_offset(&mut self, rt: u8, rn: u8, imm: u16) {
        debug_assert!(rt < 8 && rn < 8 && imm <= 124 && imm.is_multiple_of(4));
        self.emit16(0x6800 | ((imm / 4) << 6) | ((rn as u16) << 3) | (rt as u16));
    }

    pub(crate) fn ldr_w_offset(&mut self, rt: u8, rn: u8, imm: u16) {
        debug_assert!(rt < 16 && rn < 16 && imm <= 0x0fff);
        self.emit32(0xf8d0 | rn as u16, ((rt as u16) << 12) | imm);
    }

    pub(crate) fn str_offset(&mut self, rt: u8, rn: u8, imm: u16) {
        debug_assert!(rt < 8 && rn < 8 && imm <= 124 && imm.is_multiple_of(4));
        self.emit16(0x6000 | ((imm / 4) << 6) | ((rn as u16) << 3) | (rt as u16));
    }

    pub(crate) fn str_w_offset(&mut self, rt: u8, rn: u8, imm: u16) {
        debug_assert!(rt < 16 && rn < 16 && imm <= 0x0fff);
        self.emit32(0xf8c0 | rn as u16, ((rt as u16) << 12) | imm);
    }

    pub(crate) fn lsls_imm(&mut self, rd: u8, rm: u8, shift: u8) {
        debug_assert!(rd < 8 && rm < 8 && shift < 32);
        self.emit16(((shift as u16) << 6) | ((rm as u16) << 3) | (rd as u16));
    }

    pub(crate) fn movs_imm(&mut self, rd: u8, imm: u8) {
        debug_assert!(rd < 8);
        self.emit16(0x2000 | ((rd as u16) << 8) | imm as u16);
    }

    pub(crate) fn adds_imm(&mut self, rd: u8, imm: u8) {
        debug_assert!(rd < 8);
        self.emit16(0x3000 | ((rd as u16) << 8) | imm as u16);
    }

    pub(crate) fn bx_lr(&mut self) {
        self.emit16(0x4770);
    }

    pub(crate) fn blx(&mut self, rm: u8) {
        debug_assert!(rm < 16);
        self.emit16(0x4780 | ((rm as u16) << 3));
    }

    /// `bic.w r1, r1, #0x20000`
    pub(crate) fn bic_r1_bit17(&mut self) {
        self.emit32(0xf421, 0x3100);
    }

    /// `mov.w r1, #0x80000000`
    pub(crate) fn mov_r1_bit31(&mut self) {
        self.emit32(0xf04f, 0x4100);
    }

    /// Emit a conditional branch to `label`.
    pub fn branch_cond(&mut self, cond: u8, label: &'static str) {
        debug_assert!(cond < 16);
        let offset = self.code.len();
        self.emit16(0xd000 | ((cond as u16) << 8));
        self.fixups.push(Fixup {
            offset,
            label,
            kind: FixupKind::CondBranch(cond),
        });
    }

    /// Emit an unconditional branch to `label`.
    pub fn branch(&mut self, label: &'static str) {
        let offset = self.code.len();
        self.emit16(0xe000);
        self.fixups.push(Fixup {
            offset,
            label,
            kind: FixupKind::Branch,
        });
    }

    pub(crate) fn adr(&mut self, rd: u8, label: &'static str) {
        debug_assert!(rd < 8);
        let offset = self.code.len();
        self.emit16(0xa000 | ((rd as u16) << 8));
        self.fixups.push(Fixup {
            offset,
            label,
            kind: FixupKind::Adr(rd),
        });
    }

    pub(crate) fn word(&mut self, value: u32) {
        debug_assert!((self.base + self.code.len() as u32).is_multiple_of(4));
        self.code.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn align_code_to_word(&mut self) {
        while !(self.base + self.code.len() as u32).is_multiple_of(4) {
            self.emit16(NOP);
        }
    }

    fn write_u16(&mut self, offset: usize, value: u16) {
        self.code[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn label_address(&self, label: &'static str) -> Result<i64, Error> {
        let offset = self.labels.get(label).ok_or(Error::MissingLabel(label))?;
        Ok(i64::from(self.base) + i64::from(*offset))
    }

    /// Resolve labels and literal pools, returning the encoded bytes.
    pub fn finish(mut self) -> Result<Vec<u8>, Error> {
        if !self.base.is_multiple_of(2) {
            return Err(Error::UnalignedShellcode(self.base));
        }

        self.align_code_to_word();
        let pool_offset = self.code.len();
        let pool_address = i64::from(self.base) + pool_offset as i64;

        // Patch literal loads after the code and the literal pool sizes are known.
        for index in 0..self.literals.len() {
            let offset = self.literals[index].offset;
            let rd = self.literals[index].rd;
            let pc = (i64::from(self.base) + offset as i64 + 4) & !3;
            let target = pool_address + (index as i64) * 4;
            let delta = target - pc;
            if delta < 0 || delta % 4 != 0 || delta / 4 > 255 {
                return Err(Error::LiteralOutOfRange);
            }
            let instruction = 0x4800 | ((rd as u16) << 8) | ((delta / 4) as u16);
            self.write_u16(offset, instruction);
        }

        for index in 0..self.literals.len() {
            let value = self.literals[index].value;
            self.code.extend_from_slice(&value.to_le_bytes());
        }

        let fixups = std::mem::take(&mut self.fixups);
        for fixup in fixups {
            let target = self.label_address(fixup.label)?;
            let pc = i64::from(self.base) + fixup.offset as i64 + 4;
            let delta = target - pc;

            match fixup.kind {
                FixupKind::CondBranch(cond) => {
                    if delta % 2 != 0 || !(-256..=254).contains(&delta) {
                        return Err(Error::BranchOutOfRange(fixup.label));
                    }
                    let imm8 = ((delta / 2) as i8 as u8) as u16;
                    let instruction = 0xd000 | ((cond as u16) << 8) | imm8;
                    self.write_u16(fixup.offset, instruction);
                }
                FixupKind::Branch => {
                    if delta % 2 != 0 || !(-2048..=2046).contains(&delta) {
                        return Err(Error::BranchOutOfRange(fixup.label));
                    }
                    let imm11 = ((delta / 2) as i16 as u16) & 0x07ff;
                    self.write_u16(fixup.offset, 0xe000 | imm11);
                }
                FixupKind::Adr(rd) => {
                    let pc = (i64::from(self.base) + fixup.offset as i64 + 4) & !3;
                    let delta = target - pc;
                    if delta < 0 || delta % 4 != 0 || delta / 4 > 255 {
                        return Err(Error::AdrOutOfRange(fixup.label));
                    }
                    let imm8 = (delta / 4) as u16;
                    let instruction = 0xa000 | ((rd as u16) << 8) | imm8;
                    self.write_u16(fixup.offset, instruction);
                }
            }
        }

        Ok(self.code)
    }
}
