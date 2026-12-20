//! SM83 (GB-Z80) CPU — complete instruction set.
//!
//! Cycles are T-cycles (4 per M-cycle). Flags live in the high nibble of F:
//! Z $80, N $40, H $20, C $10. Memory access goes through the [`Bus`] trait
//! so the CPU knows nothing about the memory map.

use std::fmt;

#[derive(Debug)]
pub enum CpuError {
    InvalidOpcode(u16, u8),
}

impl fmt::Display for CpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CpuError::InvalidOpcode(pc, op) => {
                write!(f, "istruzione non implementata {op:#04x} a {pc:#06x}")
            }
        }
    }
}

/// Memory the CPU can reach. `interrupt_pending` returns `IE & IF & $1F`.
pub trait Bus {
    fn read(&self, addr: u16) -> u8;
    fn write(&mut self, addr: u16, val: u8);
    fn interrupt_pending(&self) -> u8 {
        0
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Sm83 {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub sp: u16,
    pub pc: u16,
    pub ime: bool,
    pub ime_scheduled: bool,
    pub halted: bool,
    pub halt_bug: bool,
}

const Z: u8 = 0x80;
const N: u8 = 0x40;
const H: u8 = 0x20;
const C: u8 = 0x10;

impl Sm83 {
    /// Post-boot state: the BIOS has run and control lands at $100 with
    /// interrupts disabled. (The real boot sequence is a later layer.)
    pub const ENTRY: u16 = 0x0100;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
        self.pc = Self::ENTRY;
    }

    fn bc(&self) -> u16 {
        u16::from_be_bytes([self.b, self.c])
    }
    fn de(&self) -> u16 {
        u16::from_be_bytes([self.d, self.e])
    }
    fn hl(&self) -> u16 {
        u16::from_be_bytes([self.h, self.l])
    }
    fn set_bc(&mut self, v: u16) {
        [self.b, self.c] = v.to_be_bytes();
    }
    fn set_de(&mut self, v: u16) {
        [self.d, self.e] = v.to_be_bytes();
    }
    fn set_hl(&mut self, v: u16) {
        [self.h, self.l] = v.to_be_bytes();
    }

    fn reg(&self, idx: u8) -> u8 {
        match idx {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => self.h,
            5 => self.l,
            6 => 0, // (HL) handled by callers
            _ => self.a,
        }
    }

    fn set_reg(&mut self, idx: u8, val: u8) {
        match idx {
            0 => self.b = val,
            1 => self.c = val,
            2 => self.d = val,
            3 => self.e = val,
            4 => self.h = val,
            5 => self.l = val,
            6 => {} // (HL) handled by callers
            _ => self.a = val,
        }
    }

    fn read16(&self, bus: &dyn Bus, addr: u16) -> u16 {
        u16::from_le_bytes([bus.read(addr), bus.read(addr.wrapping_add(1))])
    }
    fn write16(&mut self, bus: &mut dyn Bus, addr: u16, val: u16) {
        let [lo, hi] = val.to_le_bytes();
        bus.write(addr, lo);
        bus.write(addr.wrapping_add(1), hi);
    }
    fn push16(&mut self, bus: &mut dyn Bus, val: u16) {
        self.sp = self.sp.wrapping_sub(2);
        self.write16(bus, self.sp, val);
    }
    fn pop16(&mut self, bus: &dyn Bus) -> u16 {
        let v = self.read16(bus, self.sp);
        self.sp = self.sp.wrapping_add(2);
        v
    }

    fn add(&mut self, v: u8) {
        let sum = self.a as u16 + v as u16;
        self.f = if sum & 0xFF == 0 { Z } else { 0 }
            | if (self.a & 0x0F) + (v & 0x0F) > 0x0F { H } else { 0 }
            | if sum > 0xFF { C } else { 0 };
        self.a = sum as u8;
    }

    fn adc(&mut self, v: u8) {
        let cy = (self.f & C != 0) as u8;
        let sum = self.a as u16 + v as u16 + cy as u16;
        self.f = if sum & 0xFF == 0 { Z } else { 0 }
            | if (self.a & 0x0F) + (v & 0x0F) + cy > 0x0F { H } else { 0 }
            | if sum > 0xFF { C } else { 0 };
        self.a = sum as u8;
    }

    fn sub(&mut self, v: u8) {
        let r = self.a.wrapping_sub(v);
        self.f = N
            | if r == 0 { Z } else { 0 }
            | if (self.a & 0x0F) < (v & 0x0F) { H } else { 0 }
            | if self.a < v { C } else { 0 };
        self.a = r;
    }

    fn sbc(&mut self, v: u8) {
        let cy = (self.f & C != 0) as u16;
        let sum = (self.a as u16).wrapping_sub(v as u16).wrapping_sub(cy);
        self.f = N
            | if sum & 0xFF == 0 { Z } else { 0 }
            | if (self.a & 0x0F) < (v & 0x0F) + cy as u8 { H } else { 0 }
            | if sum & 0x100 != 0 { C } else { 0 };
        self.a = sum as u8;
    }

    fn alu(&mut self, which: u8, v: u8) {
        match which {
            0 => self.add(v),
            1 => self.adc(v),
            2 => self.sub(v),
            3 => self.sbc(v),
            4 => {
                self.a &= v;
                self.f = if self.a == 0 { Z } else { 0 } | H;
            }
            5 => {
                self.a ^= v;
                self.f = if self.a == 0 { Z } else { 0 };
            }
            6 => {
                self.a |= v;
                self.f = if self.a == 0 { Z } else { 0 };
            }
            _ => {
                let a = self.a;
                self.sub(v);
                self.a = a;
            }
        }
    }

    fn inc(&mut self, v: u8) -> u8 {
        let r = v.wrapping_add(1);
        self.f = self.f & C
            | if r == 0 { Z } else { 0 }
            | if v & 0x0F == 0x0F { H } else { 0 };
        r
    }

    fn dec(&mut self, v: u8) -> u8 {
        let r = v.wrapping_sub(1);
        self.f = self.f & C | N
            | if r == 0 { Z } else { 0 }
            | if v & 0x0F == 0 { H } else { 0 };
        r
    }

    fn add_hl(&mut self, v: u16) {
        let hl = self.hl();
        let r = hl.wrapping_add(v);
        self.f = self.f & Z
            | if (hl & 0x0FFF) + (v & 0x0FFF) > 0x0FFF { H } else { 0 }
            | if hl as u32 + v as u32 > 0xFFFF { C } else { 0 };
        self.set_hl(r);
    }

    fn add_sp_e(&mut self, e: i8) {
        let sp = self.sp;
        let r = sp.wrapping_add(e as i16 as u16);
        let e16 = e as i16 as u16;
        self.f = 0
            | if (sp & 0x0F) + (e16 & 0x0F) > 0x0F { H } else { 0 }
            | if (sp & 0xFF).wrapping_add(e16 & 0xFF) > 0xFF { C } else { 0 };
        self.sp = r;
    }

    fn cond(&self, idx: u8) -> bool {
        match idx {
            0 => self.f & Z == 0,
            1 => self.f & Z != 0,
            2 => self.f & C == 0,
            _ => self.f & C != 0,
        }
    }

    fn daa(&mut self) {
        let mut carry = self.f & C != 0;
        let mut a = self.a;
        if self.f & N == 0 {
            if self.f & H != 0 || a & 0x0F > 0x09 {
                a = a.wrapping_add(0x06);
            }
            if self.f & C != 0 || a > 0x99 {
                a = a.wrapping_add(0x60);
                carry = true;
            }
        } else {
            if self.f & H != 0 {
                a = a.wrapping_sub(0x06);
            }
            if carry {
                a = a.wrapping_sub(0x60);
            }
        }
        self.a = a;
        self.f = if a == 0 { Z } else { 0 } | if carry { C } else { 0 };
    }

    fn rot(&mut self, which: u8, v: u8) -> u8 {
        let (r, cy) = match which {
            0 => {
                let cy = v >> 7;
                (v.rotate_left(1), cy)
            }
            1 => {
                let cy = v & 1;
                (v.rotate_right(1), cy)
            }
            2 => {
                let cy = v >> 7;
                (v << 1 | (self.f & C != 0) as u8, cy)
            }
            3 => {
                let cy = v & 1;
                (v >> 1 | if self.f & C != 0 { 0x80 } else { 0 }, cy)
            }
            4 => (v << 1, v >> 7),
            5 => {
                let cy = v & 1;
                (v >> 1 | v & 0x80, cy)
            }
            6 => (v.swap_bits(), 0),
            _ => (v >> 1, v & 1),
        };
        self.f = if r == 0 { Z } else { 0 } | if cy != 0 { C } else { 0 };
        r
    }

    /// Execute one instruction; returns the T-cycles it took.
    pub fn step(&mut self, bus: &mut dyn Bus) -> Result<u32, CpuError> {
        // EI takes effect after the instruction that follows it: enable IME
        // now but defer interrupt service until the step after next.
        let mut just_enabled = false;
        if self.ime_scheduled {
            self.ime = true;
            self.ime_scheduled = false;
            just_enabled = true;
        }

        let pending = bus.interrupt_pending();
        if self.halted && pending != 0 {
            self.halted = false;
        }
        if self.ime && pending != 0 && !just_enabled {
            self.ime = false;
            let bit = pending.trailing_zeros();
            self.push16(bus, self.pc);
            self.pc = 0x40 + (bit as u16) * 8;
            return Ok(20);
        }

        if self.halted {
            return Ok(4);
        }

        let pc0 = self.pc;
        let op = bus.read(pc0);
        self.pc = pc0.wrapping_add(1);
        if self.halt_bug {
            // The bug re-reads the opcode byte: leave PC on it so the
            // operand fetches see it a second time.
            self.halt_bug = false;
            self.pc = pc0;
        }

        macro_rules! imm8 {
            () => {{
                let v = bus.read(self.pc);
                self.pc = self.pc.wrapping_add(1);
                v
            }};
        }
        macro_rules! imm16 {
            () => {{
                let lo = bus.read(self.pc);
                let hi = bus.read(self.pc.wrapping_add(1));
                self.pc = self.pc.wrapping_add(2);
                u16::from_le_bytes([lo, hi])
            }};
        }
        macro_rules! hl_read {
            () => {{
                let a = self.hl();
                bus.read(a)
            }};
        }
        macro_rules! hl_write {
            ($v:expr) => {{
                let a = self.hl();
                bus.write(a, $v);
            }};
        }
        macro_rules! cond_step {
            ($idx:expr, $taken:expr, $untaken:expr) => {{
                if self.cond($idx) {
                    $taken
                } else {
                    $untaken
                }
            }};
        }

        match op {
            0x00 => Ok(4), // NOP
            0x01 => {
                let v = imm16!();
                self.set_bc(v);
                Ok(12)
            }
            0x02 => {
                let a = self.a;
                bus.write(self.bc(), a);
                Ok(8)
            }
            0x03 => {
                self.set_bc(self.bc().wrapping_add(1));
                Ok(8)
            }
            0x04 => {
                let v = self.inc(self.b);
                self.b = v;
                Ok(4)
            }
            0x05 => {
                let v = self.dec(self.b);
                self.b = v;
                Ok(4)
            }
            0x06 => {
                self.b = imm8!();
                Ok(8)
            }
            0x07 => {
                self.a = self.rot(0, self.a);
                self.f &= !Z;
                Ok(4)
            }
            0x08 => {
                let a = imm16!();
                self.write16(bus, a, self.sp);
                Ok(20)
            }
            0x09 => {
                self.add_hl(self.bc());
                Ok(8)
            }
            0x0A => {
                self.a = bus.read(self.bc());
                Ok(8)
            }
            0x0B => {
                self.set_bc(self.bc().wrapping_sub(1));
                Ok(8)
            }
            0x0C => {
                let v = self.inc(self.c);
                self.c = v;
                Ok(4)
            }
            0x0D => {
                let v = self.dec(self.c);
                self.c = v;
                Ok(4)
            }
            0x0E => {
                self.c = imm8!();
                Ok(8)
            }
            0x0F => {
                self.a = self.rot(1, self.a);
                self.f &= !Z;
                Ok(4)
            }
            0x10 => {
                imm8!(); // STOP consumes the following byte
                Ok(4)
            }
            0x11 => {
                let v = imm16!();
                self.set_de(v);
                Ok(12)
            }
            0x12 => {
                let a = self.a;
                bus.write(self.de(), a);
                Ok(8)
            }
            0x13 => {
                self.set_de(self.de().wrapping_add(1));
                Ok(8)
            }
            0x14 => {
                let v = self.inc(self.d);
                self.d = v;
                Ok(4)
            }
            0x15 => {
                let v = self.dec(self.d);
                self.d = v;
                Ok(4)
            }
            0x16 => {
                self.d = imm8!();
                Ok(8)
            }
            0x17 => {
                self.a = self.rot(2, self.a);
                self.f &= !Z;
                Ok(4)
            }
            0x18 => {
                let e = imm8!() as i8;
                self.pc = self.pc.wrapping_add(e as i16 as u16);
                Ok(12)
            }
            0x19 => {
                self.add_hl(self.de());
                Ok(8)
            }
            0x1A => {
                self.a = bus.read(self.de());
                Ok(8)
            }
            0x1B => {
                self.set_de(self.de().wrapping_sub(1));
                Ok(8)
            }
            0x1C => {
                let v = self.inc(self.e);
                self.e = v;
                Ok(4)
            }
            0x1D => {
                let v = self.dec(self.e);
                self.e = v;
                Ok(4)
            }
            0x1E => {
                self.e = imm8!();
                Ok(8)
            }
            0x1F => {
                self.a = self.rot(3, self.a);
                self.f &= !Z;
                Ok(4)
            }
            0x20 => cond_step!(
                0,
                {
                    let e = imm8!() as i8;
                    self.pc = self.pc.wrapping_add(e as i16 as u16);
                    Ok(12)
                },
                Ok(8)
            ),
            0x21 => {
                let v = imm16!();
                self.set_hl(v);
                Ok(12)
            }
            0x22 => {
                let a = self.a;
                let hl = self.hl();
                bus.write(hl, a);
                self.set_hl(hl.wrapping_add(1));
                Ok(8)
            }
            0x23 => {
                self.set_hl(self.hl().wrapping_add(1));
                Ok(8)
            }
            0x24 => {
                let v = self.inc(self.h);
                self.h = v;
                Ok(4)
            }
            0x25 => {
                let v = self.dec(self.h);
                self.h = v;
                Ok(4)
            }
            0x26 => {
                self.h = imm8!();
                Ok(8)
            }
            0x27 => {
                self.daa();
                Ok(4)
            }
            0x28 => cond_step!(
                1,
                {
                    let e = imm8!() as i8;
                    self.pc = self.pc.wrapping_add(e as i16 as u16);
                    Ok(12)
                },
                Ok(8)
            ),
            0x29 => {
                self.add_hl(self.hl());
                Ok(8)
            }
            0x2A => {
                let hl = self.hl();
                self.a = bus.read(hl);
                self.set_hl(hl.wrapping_add(1));
                Ok(8)
            }
            0x2B => {
                self.set_hl(self.hl().wrapping_sub(1));
                Ok(8)
            }
            0x2C => {
                let v = self.inc(self.l);
                self.l = v;
                Ok(4)
            }
            0x2D => {
                let v = self.dec(self.l);
                self.l = v;
                Ok(4)
            }
            0x2E => {
                self.l = imm8!();
                Ok(8)
            }
            0x2F => {
                self.a = !self.a;
                self.f = self.f & (Z | C) | N | H;
                Ok(4)
            }
            0x30 => cond_step!(
                2,
                {
                    let e = imm8!() as i8;
                    self.pc = self.pc.wrapping_add(e as i16 as u16);
                    Ok(12)
                },
                Ok(8)
            ),
            0x31 => {
                self.sp = imm16!();
                Ok(12)
            }
            0x32 => {
                let a = self.a;
                let hl = self.hl();
                bus.write(hl, a);
                self.set_hl(hl.wrapping_sub(1));
                Ok(8)
            }
            0x33 => {
                self.sp = self.sp.wrapping_add(1);
                Ok(8)
            }
            0x34 => {
                let v = hl_read!();
                hl_write!(self.inc(v));
                Ok(12)
            }
            0x35 => {
                let v = hl_read!();
                hl_write!(self.dec(v));
                Ok(12)
            }
            0x36 => {
                let v = imm8!();
                hl_write!(v);
                Ok(12)
            }
            0x37 => {
                self.f = self.f & Z | C;
                Ok(4)
            }
            0x38 => cond_step!(
                3,
                {
                    let e = imm8!() as i8;
                    self.pc = self.pc.wrapping_add(e as i16 as u16);
                    Ok(12)
                },
                Ok(8)
            ),
            0x39 => {
                self.add_hl(self.sp);
                Ok(8)
            }
            0x3A => {
                let hl = self.hl();
                self.a = bus.read(hl);
                self.set_hl(hl.wrapping_sub(1));
                Ok(8)
            }
            0x3B => {
                self.sp = self.sp.wrapping_sub(1);
                Ok(8)
            }
            0x3C => {
                let v = self.inc(self.a);
                self.a = v;
                Ok(4)
            }
            0x3D => {
                let v = self.dec(self.a);
                self.a = v;
                Ok(4)
            }
            0x3E => {
                self.a = imm8!();
                Ok(8)
            }
            0x3F => {
                self.f = self.f & (Z | C);
                self.f ^= C;
                Ok(4)
            }
            0x76 => {
                let pending_now = bus.interrupt_pending();
                if !self.ime && pending_now != 0 {
                    self.halt_bug = true;
                } else {
                    self.halted = true;
                }
                Ok(4)
            }
            0x40..=0x7F => {
                let (dst, src) = (op >> 3 & 7, op & 7);
                let v = if src == 6 { hl_read!() } else { self.reg(src) };
                if dst == 6 {
                    hl_write!(v);
                    Ok(8)
                } else {
                    self.set_reg(dst, v);
                    Ok(4)
                }
            }
            0x80..=0xBF => {
                let (which, src) = (op >> 3 & 7, op & 7);
                let v = if src == 6 { hl_read!() } else { self.reg(src) };
                let cycles = if src == 6 { 8 } else { 4 };
                self.alu(which, v);
                Ok(cycles)
            }
            0xC0 => cond_step!(
                0,
                {
                    self.pc = self.pop16(bus);
                    Ok(20)
                },
                Ok(8)
            ),
            0xC1 => {
                let v = self.pop16(bus);
                self.set_bc(v);
                Ok(12)
            }
            0xC2 => cond_step!(
                0,
                {
                    self.pc = imm16!();
                    Ok(16)
                },
                Ok(12)
            ),
            0xC3 => {
                self.pc = imm16!();
                Ok(16)
            }
            0xC4 => cond_step!(
                0,
                {
                    let a = imm16!();
                    self.push16(bus, self.pc);
                    self.pc = a;
                    Ok(24)
                },
                Ok(12)
            ),
            0xC5 => {
                let v = self.bc();
                self.push16(bus, v);
                Ok(16)
            }
            0xC6 => {
                let v = imm8!();
                self.add(v);
                Ok(8)
            }
            0xC7 => {
                self.push16(bus, self.pc);
                self.pc = 0x00;
                Ok(16)
            }
            0xC8 => cond_step!(
                1,
                {
                    self.pc = self.pop16(bus);
                    Ok(20)
                },
                Ok(8)
            ),
            0xC9 => {
                self.pc = self.pop16(bus);
                Ok(16)
            }
            0xCA => cond_step!(
                1,
                {
                    self.pc = imm16!();
                    Ok(16)
                },
                Ok(12)
            ),
            0xCB => {
                let sub = imm8!();
                let (which, idx) = (sub >> 3 & 7, sub & 7);
                if sub < 0x40 {
                    let v = if idx == 6 { hl_read!() } else { self.reg(idx) };
                    let r = self.rot(which, v);
                    if idx == 6 {
                        hl_write!(r);
                        Ok(16)
                    } else {
                        self.set_reg(idx, r);
                        Ok(8)
                    }
                } else if sub < 0x80 {
                    let v = if idx == 6 { hl_read!() } else { self.reg(idx) };
                    self.f = (self.f & C) | if v & (1 << which) == 0 { Z } else { 0 } | H;
                    if idx == 6 {
                        Ok(12)
                    } else {
                        Ok(8)
                    }
                } else {
                    let v = if idx == 6 { hl_read!() } else { self.reg(idx) };
                    let bit = 1 << which;
                    let r = if sub < 0xC0 { v & !bit } else { v | bit };
                    if idx == 6 {
                        hl_write!(r);
                        Ok(16)
                    } else {
                        self.set_reg(idx, r);
                        Ok(8)
                    }
                }
            }
            0xCC => cond_step!(
                1,
                {
                    let a = imm16!();
                    self.push16(bus, self.pc);
                    self.pc = a;
                    Ok(24)
                },
                Ok(12)
            ),
            0xCD => {
                let a = imm16!();
                self.push16(bus, self.pc);
                self.pc = a;
                Ok(24)
            }
            0xCE => {
                let v = imm8!();
                self.adc(v);
                Ok(8)
            }
            0xCF => {
                self.push16(bus, self.pc);
                self.pc = 0x08;
                Ok(16)
            }
            0xD0 => cond_step!(
                2,
                {
                    self.pc = self.pop16(bus);
                    Ok(20)
                },
                Ok(8)
            ),
            0xD1 => {
                let v = self.pop16(bus);
                self.set_de(v);
                Ok(12)
            }
            0xD2 => cond_step!(
                2,
                {
                    self.pc = imm16!();
                    Ok(16)
                },
                Ok(12)
            ),
            0xD4 => cond_step!(
                2,
                {
                    let a = imm16!();
                    self.push16(bus, self.pc);
                    self.pc = a;
                    Ok(24)
                },
                Ok(12)
            ),
            0xD5 => {
                let v = self.de();
                self.push16(bus, v);
                Ok(16)
            }
            0xD6 => {
                let v = imm8!();
                self.sub(v);
                Ok(8)
            }
            0xD7 => {
                self.push16(bus, self.pc);
                self.pc = 0x10;
                Ok(16)
            }
            0xD8 => cond_step!(
                3,
                {
                    self.pc = self.pop16(bus);
                    Ok(20)
                },
                Ok(8)
            ),
            0xD9 => {
                self.pc = self.pop16(bus);
                self.ime = true;
                Ok(16)
            }
            0xDA => cond_step!(
                3,
                {
                    self.pc = imm16!();
                    Ok(16)
                },
                Ok(12)
            ),
            0xDC => cond_step!(
                3,
                {
                    let a = imm16!();
                    self.push16(bus, self.pc);
                    self.pc = a;
                    Ok(24)
                },
                Ok(12)
            ),
            0xDE => {
                let v = imm8!();
                self.sbc(v);
                Ok(8)
            }
            0xDF => {
                self.push16(bus, self.pc);
                self.pc = 0x18;
                Ok(16)
            }
            0xE0 => {
                let a = 0xFF00 | imm8!() as u16;
                let v = self.a;
                bus.write(a, v);
                Ok(12)
            }
            0xE1 => {
                let v = self.pop16(bus);
                self.set_hl(v);
                Ok(12)
            }
            0xE2 => {
                let a = 0xFF00 | self.c as u16;
                let v = self.a;
                bus.write(a, v);
                Ok(8)
            }
            0xE5 => {
                let v = self.hl();
                self.push16(bus, v);
                Ok(16)
            }
            0xE6 => {
                let v = imm8!();
                self.alu(4, v);
                Ok(8)
            }
            0xE7 => {
                self.push16(bus, self.pc);
                self.pc = 0x20;
                Ok(16)
            }
            0xE8 => {
                let e = imm8!() as i8;
                self.add_sp_e(e);
                Ok(16)
            }
            0xE9 => {
                self.pc = self.hl();
                Ok(4)
            }
            0xEA => {
                let a = imm16!();
                let v = self.a;
                bus.write(a, v);
                Ok(16)
            }
            0xEE => {
                let v = imm8!();
                self.alu(5, v);
                Ok(8)
            }
            0xEF => {
                self.push16(bus, self.pc);
                self.pc = 0x28;
                Ok(16)
            }
            0xF0 => {
                let a = 0xFF00 | imm8!() as u16;
                self.a = bus.read(a);
                Ok(12)
            }
            0xF1 => {
                let v = self.pop16(bus);
                self.a = (v >> 8) as u8;
                self.f = (v & 0xFF) as u8 & 0xF0;
                Ok(12)
            }
            0xF2 => {
                let a = 0xFF00 | self.c as u16;
                self.a = bus.read(a);
                Ok(8)
            }
            0xF3 => {
                self.ime = false;
                Ok(4)
            }
            0xF5 => {
                let v = ((self.a as u16) << 8) | self.f as u16;
                self.push16(bus, v);
                Ok(16)
            }
            0xF6 => {
                let v = imm8!();
                self.alu(6, v);
                Ok(8)
            }
            0xF7 => {
                self.push16(bus, self.pc);
                self.pc = 0x30;
                Ok(16)
            }
            0xF8 => {
                let e = imm8!() as i8;
                let sp = self.sp;
                self.add_sp_e(e);
                self.set_hl(sp.wrapping_add(e as i16 as u16));
                Ok(12)
            }
            0xF9 => {
                self.sp = self.hl();
                Ok(8)
            }
            0xFA => {
                let a = imm16!();
                self.a = bus.read(a);
                Ok(16)
            }
            0xFB => {
                self.ime_scheduled = true;
                Ok(4)
            }
            0xFE => {
                let v = imm8!();
                self.alu(7, v);
                Ok(8)
            }
            0xFF => {
                self.push16(bus, self.pc);
                self.pc = 0x38;
                Ok(16)
            }
            _ => Err(CpuError::InvalidOpcode(pc0, op)),
        }
    }
}

trait SwapBits {
    fn swap_bits(self) -> u8;
}
impl SwapBits for u8 {
    fn swap_bits(self) -> u8 {
        self.rotate_left(4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestBus {
        mem: [u8; 0x10000],
    }

    impl TestBus {
        fn new() -> Self {
            Self { mem: [0; 0x10000] }
        }
        fn load(&mut self, addr: u16, bytes: &[u8]) {
            self.mem[addr as usize..addr as usize + bytes.len()].copy_from_slice(bytes);
        }
        fn run(&mut self, cpu: &mut Sm83, steps: usize) {
            for _ in 0..steps {
                cpu.step(self).unwrap();
            }
        }
    }

    impl Bus for TestBus {
        fn read(&self, addr: u16) -> u8 {
            self.mem[addr as usize]
        }
        fn write(&mut self, addr: u16, val: u8) {
            self.mem[addr as usize] = val;
        }
    }

    fn cpu_with(rom: &[u8]) -> (Sm83, TestBus) {
        let mut cpu = Sm83::new();
        cpu.reset();
        let mut bus = TestBus::new();
        bus.load(0x0100, rom);
        (cpu, bus)
    }

    #[test]
    fn reset_lands_at_entry() {
        let mut cpu = Sm83::new();
        cpu.reset();
        assert_eq!(cpu.pc, Sm83::ENTRY);
        assert!(!cpu.ime);
    }

    #[test]
    fn loads_immediates_and_math() {
        let (mut cpu, mut bus) = cpu_with(&[
            0x3E, 0x12, // LD A,$12
            0x06, 0x30, // LD B,$30
            0x80, // ADD A,B
            0x0E, 0xF0, // LD C,$F0
            0x81, // ADD A,C
        ]);
        bus.run(&mut cpu, 3);
        assert_eq!(cpu.a, 0x42); // $12 + $30
        assert_eq!(cpu.f & Z, 0);
        bus.run(&mut cpu, 2);
        assert_eq!(cpu.a, 0x32); // $42 + $F0 wraps
        assert_eq!(cpu.f & C, C);
        assert_eq!(cpu.f & Z, 0);
    }

    #[test]
    fn flags_and_conditional_jumps() {
        // LD A,$00; CP $00 -> Z; JR Z,taken
        let (mut cpu, mut bus) = cpu_with(&[0x3E, 0x00, 0xFE, 0x00, 0x28, 0x04, 0x00, 0x00]);
        bus.run(&mut cpu, 3);
        assert_eq!(cpu.pc, 0x010A);
        assert_eq!(cpu.f, Z | N);
    }

    #[test]
    fn carry_maths_via_adc() {
        let (mut cpu, mut bus) = cpu_with(&[
            0x3E, 0x00, // LD A,$00
            0x06, 0x01, // LD B,$01
            0x90, // SUB B -> A=$FF, C=1 (borrow)
            0xCE, 0x00, // ADC A,$00 -> $FF + 0 + carry
        ]);
        bus.run(&mut cpu, 4);
        assert_eq!(cpu.a, 0x00);
        assert_eq!(cpu.f, Z | H | C);
    }

    #[test]
    fn cb_rotates_and_bits() {
        // LD A,$85; SWAP A; BIT 0,A
        let (mut cpu, mut bus) = cpu_with(&[0x3E, 0x85, 0xCB, 0x37, 0xCB, 0x47]);
        bus.run(&mut cpu, 3);
        assert_eq!(cpu.a, 0x58);
        assert_eq!(cpu.f & Z, Z, "bit 0 of $58 is clear, so BIT must set Z");
    }

    #[test]
    fn stack_push_pop_call_ret() {
        let (mut cpu, mut bus) = cpu_with(&[
            0x31, 0x00, 0xFE, // LD SP,$FE00
            0xCD, 0x06, 0x01, // CALL $0106
            0x00, 0x00, 0xC9, // RET
        ]);
        bus.run(&mut cpu, 2);
        assert_eq!(cpu.pc, 0x0106);
        assert_eq!(cpu.sp, 0xFDFE);
        bus.run(&mut cpu, 2);
        assert_eq!(cpu.pc, 0x0108);
        bus.run(&mut cpu, 1);
        assert_eq!(cpu.pc, 0x0106);
        assert_eq!(cpu.sp, 0xFE00);
    }

    struct IntBus(TestBus, u8);

    impl Bus for IntBus {
        fn read(&self, addr: u16) -> u8 {
            self.0.read(addr)
        }
        fn write(&mut self, addr: u16, val: u8) {
            self.0.write(addr, val);
        }
        fn interrupt_pending(&self) -> u8 {
            self.1
        }
    }

    #[test]
    fn ei_delays_interrupt_until_after_next_instruction() {
        let mut cpu = Sm83::new();
        cpu.reset();
        let mut bus = IntBus(TestBus::new(), 1); // VBlank requested
        bus.0.load(0x0100, &[0xFB, 0x00, 0x00]); // EI; NOP; NOP
        cpu.step(&mut bus).unwrap(); // EI
        assert!(!cpu.ime);
        cpu.step(&mut bus).unwrap(); // NOP: no interrupt served yet
        assert_eq!(cpu.pc, 0x0102);
        cpu.step(&mut bus).unwrap(); // interrupt served instead of the last NOP
        assert_eq!(cpu.pc, 0x40);
        assert_eq!(cpu.sp, 0xFFFE);
    }


    #[test]
    fn halt_sleeps_and_wakes_on_interrupt() {
        let mut cpu = Sm83::new();
        cpu.reset();
        let mut bus = IntBus(TestBus::new(), 0);
        bus.0.load(0x0100, &[0xF3, 0x76, 0xFB, 0x00]); // DI; HALT; EI; NOP
        bus.0.mem[0xFFFF] = 1; // IE = VBlank (IF still clear)
        cpu.step(&mut bus).unwrap(); // DI
        cpu.step(&mut bus).unwrap(); // HALT
        assert!(cpu.halted);
        bus.1 = 1; // VBlank arrives
        cpu.step(&mut bus).unwrap(); // wakes, IME still off (DI), executes EI
        assert!(!cpu.halted);
        cpu.step(&mut bus).unwrap(); // NOP
        cpu.step(&mut bus).unwrap(); // interrupt served
        assert_eq!(cpu.pc, 0x40);
    }

    #[test]
    fn daa_bcd_add_and_sub() {
        // BCD addition: 0x45 + 0x38 = 0x83
        let (mut cpu, mut bus) = cpu_with(&[0x3E, 0x45, 0xC6, 0x38, 0x27]);
        bus.run(&mut cpu, 4);
        assert_eq!(cpu.a, 0x83);
        assert_eq!(cpu.f & C, 0);
        // BCD subtraction: 0x45 - 0x38 -> 0x0D with half-borrow, DAA -> 0x07
        let (mut cpu, mut bus) = cpu_with(&[0x3E, 0x45, 0xD6, 0x38, 0x27]);
        bus.run(&mut cpu, 4);
        assert_eq!(cpu.a, 0x07);
    }

    #[test]
    fn invalid_opcode_reports_error() {
        let (mut cpu, mut bus) = cpu_with(&[0xD3]);
        assert!(cpu.step(&mut bus).is_err());
    }
}
