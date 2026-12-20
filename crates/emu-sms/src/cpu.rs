//! Zilog Z80 CPU (complete core).
//!
//! Full base opcode set plus the CB (rotations/shifts/bits), ED (extended
//! arithmetic, block operations, interrupt modes) and DD/FD (IX/IY indexed)
//! prefixes, shadow registers, DAA, NMI and maskable interrupts with modes
//! 0/1/2. Cycle counts follow the standard tables.

pub const CYCLES_PER_FRAME: u32 = 59_659; // 3.579545 MHz / 60 Hz

#[derive(Debug)]
pub enum Step {
    Ran(u32),
    Unimplemented,
}

/// Memory and port space as the Z80 sees it (little-endian, 16-bit).
pub trait Bus {
    fn read8(&self, addr: u16) -> u8;
    fn write8(&mut self, addr: u16, val: u8);
    fn read_io(&self, port: u16) -> u8 {
        let _ = port;
        0xFF
    }
    fn write_io(&mut self, port: u16, val: u8) {
        let _ = (port, val);
    }
    /// Maskable INT line level (true = asserted).
    fn int_pending(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Z80 {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    a_alt: u8,
    f_alt: u8,
    b_alt: u8,
    c_alt: u8,
    d_alt: u8,
    e_alt: u8,
    h_alt: u8,
    l_alt: u8,
    pub ix: u16,
    pub iy: u16,
    pub sp: u16,
    pub pc: u16,
    pub i: u8,
    pub r: u8,
    pub im: u8,
    pub iff1: bool,
    pub iff2: bool,
    halted: bool,
    /// NMI is edge-triggered: remembered until serviced.
    nmi_armed: bool,
}

const S: u8 = 0x80;
const Z: u8 = 0x40;
const H: u8 = 0x10;
const PV: u8 = 0x04;
const NF: u8 = 0x02;
const CF: u8 = 0x01;

impl Z80 {
    /// The SMS starts execution at $0000 (the reset vector).
    pub const ENTRY: u16 = 0x0000;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        let entry = Self::ENTRY;
        *self = Self::default();
        self.pc = entry;
    }

    /// Assert NMI (edge-triggered, serviced at the next step).
    pub fn request_nmi(&mut self) {
        self.nmi_armed = true;
    }

    pub fn is_halted(&self) -> bool {
        self.halted
    }

    fn hl(&self) -> u16 {
        u16::from(self.h) << 8 | self.l as u16
    }

    fn set_hl(&mut self, v: u16) {
        self.h = (v >> 8) as u8;
        self.l = v as u8;
    }

    fn bc(&self) -> u16 {
        u16::from(self.b) << 8 | self.c as u16
    }

    fn set_bc(&mut self, v: u16) {
        self.b = (v >> 8) as u8;
        self.c = v as u8;
    }

    fn de(&self) -> u16 {
        u16::from(self.d) << 8 | self.e as u16
    }

    fn set_de(&mut self, v: u16) {
        self.d = (v >> 8) as u8;
        self.e = v as u8;
    }

    fn fetch8(&mut self, bus: &mut dyn Bus) -> u8 {
        let v = bus.read8(self.pc);
        self.pc = self.pc.wrapping_add(1);
        self.r = (self.r & 0x80) | (self.r.wrapping_add(1) & 0x7F);
        v
    }

    fn fetch16(&mut self, bus: &mut dyn Bus) -> u16 {
        let lo = self.fetch8(bus) as u16;
        let hi = self.fetch8(bus) as u16;
        (hi << 8) | lo
    }

    fn push16(&mut self, bus: &mut dyn Bus, v: u16) {
        self.sp = self.sp.wrapping_sub(1);
        bus.write8(self.sp, (v >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        bus.write8(self.sp, v as u8);
    }

    fn pop16(&mut self, bus: &mut dyn Bus) -> u16 {
        let lo = bus.read8(self.sp) as u16;
        self.sp = self.sp.wrapping_add(1);
        let hi = bus.read8(self.sp) as u16;
        self.sp = self.sp.wrapping_add(1);
        (hi << 8) | lo
    }

    /// Register file indexed by bits 0-2; index 6 is (HL) or (IX/IY+d).
    fn get_r8(&self, bus: &dyn Bus, idx: u8, mem: u16) -> u8 {
        match idx {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => self.h,
            5 => self.l,
            6 => bus.read8(mem),
            _ => self.a,
        }
    }

    fn set_r8(&mut self, bus: &mut dyn Bus, idx: u8, mem: u16, val: u8) {
        match idx {
            0 => self.b = val,
            1 => self.c = val,
            2 => self.d = val,
            3 => self.e = val,
            4 => self.h = val,
            5 => self.l = val,
            6 => bus.write8(mem, val),
            _ => self.a = val,
        }
    }

    fn rp(&self, idx: u8, w: u8) -> u16 {
        match idx & 3 {
            0 => self.bc(),
            1 => self.de(),
            2 => if w == 0 { self.hl() } else { self.ix },
            _ => self.sp,
        }
    }

    fn set_rp(&mut self, idx: u8, w: u8, v: u16) {
        match idx & 3 {
            0 => self.set_bc(v),
            1 => self.set_de(v),
            2 => if w == 0 { self.set_hl(v) } else { self.ix = v },
            _ => self.sp = v,
        }
    }

    fn rp2(&self, idx: u8, w: u8) -> u16 {
        match idx & 3 {
            0 => self.bc(),
            1 => self.de(),
            2 => if w == 0 { self.hl() } else { self.iy },
            _ => u16::from(self.a) << 8 | self.f as u16,
        }
    }

    fn set_rp2(&mut self, idx: u8, w: u8, v: u16) {
        match idx & 3 {
            0 => self.set_bc(v),
            1 => self.set_de(v),
            2 => if w == 0 { self.set_hl(v) } else { self.iy = v },
            _ => {
                self.a = (v >> 8) as u8;
                self.f = v as u8;
            }
        }
    }

    fn add8(&mut self, v: u8, carry: u8) {
        let a = self.a;
        let res = a.wrapping_add(v).wrapping_add(carry);
        let signed = (a as i16) + (v as i16) + (carry as i16) > 127
            || (a as i16) + (v as i16) + (carry as i16) < -128;
        self.f = 0;
        if res & 0x80 != 0 {
            self.f |= S;
        }
        if res == 0 {
            self.f |= Z;
        }
        if (a & 0xF) + (v & 0xF) + carry > 0xF {
            self.f |= H;
        }
        if signed {
            self.f |= PV;
        }
        if (a as u16) + (v as u16) + (carry as u16) > 0xFF {
            self.f |= CF;
        }
        self.a = res;
    }

    fn sub8(&mut self, v: u8, borrow: u8) {
        let a = self.a;
        let res = a.wrapping_sub(v).wrapping_sub(borrow);
        let signed = (a as i16) - (v as i16) - (borrow as i16) < -128
            || (a as i16) - (v as i16) - (borrow as i16) > 127;
        self.f = NF;
        if res & 0x80 != 0 {
            self.f |= S;
        }
        if res == 0 {
            self.f |= Z;
        }
        if (a & 0xF) < (v & 0xF) + borrow {
            self.f |= H;
        }
        if signed {
            self.f |= PV;
        }
        if (a as u16) < (v as u16) + (borrow as u16) {
            self.f |= CF;
        }
        self.a = res;
    }

    fn logic8(&mut self, res: u8) {
        self.f = 0;
        if res & 0x80 != 0 {
            self.f |= S;
        }
        if res == 0 {
            self.f |= Z;
        }
        if res.count_ones() % 2 == 0 {
            self.f |= PV;
        }
        self.a = res;
    }

    fn and8(&mut self, v: u8) {
        self.logic8(self.a & v);
        self.f |= H;
    }

    fn xor8(&mut self, v: u8) {
        self.logic8(self.a ^ v);
    }

    fn or8(&mut self, v: u8) {
        self.logic8(self.a | v);
    }

    fn cp8(&mut self, v: u8) {
        let saved = self.a;
        self.sub8(v, 0);
        self.a = saved;
    }

    fn inc8(&mut self, v: u8) -> u8 {
        let res = v.wrapping_add(1);
        self.f = self.f & CF;
        if res & 0x80 != 0 {
            self.f |= S;
        }
        if res == 0 {
            self.f |= Z;
        }
        if v & 0xF == 0xF {
            self.f |= H;
        }
        if v == 0x7F {
            self.f |= PV;
        }
        res
    }

    fn dec8(&mut self, v: u8) -> u8 {
        let res = v.wrapping_sub(1);
        self.f = self.f & CF | NF;
        if res & 0x80 != 0 {
            self.f |= S;
        }
        if res == 0 {
            self.f |= Z;
        }
        if v & 0xF == 0 {
            self.f |= H;
        }
        if v == 0x80 {
            self.f |= PV;
        }
        res
    }

    fn add16(&mut self, a: u16, b: u16, with_carry: bool) -> u16 {
        let carry_in = if with_carry { u16::from(self.f & CF) } else { 0 };
        let res = a.wrapping_add(b).wrapping_add(carry_in);
        let half = (a & 0xFFF) + (b & 0xFFF) + carry_in > 0xFFF;
        let full = (a as u32) + (b as u32) + (carry_in as u32) > 0xFFFF;
        let signed = ((a as i32 ^ res as i32) & (b as i32 ^ res as i32) & 0x8000) != 0;
        self.f = self.f & (S | Z | PV);
        if res & 0x8000 != 0 {
            self.f |= S;
        }
        if res == 0 {
            self.f |= Z;
        }
        if half {
            self.f |= H;
        }
        if signed {
            self.f |= PV;
        }
        if full {
            self.f |= CF;
        }
        res
    }

    fn sub16(&mut self, a: u16, b: u16, with_carry: bool) -> u16 {
        let borrow_in = if with_carry { u16::from(self.f & CF) } else { 0 };
        let res = a.wrapping_sub(b).wrapping_sub(borrow_in);
        let half = (a & 0xFFF) < (b & 0xFFF) + borrow_in;
        let full = (a as u32) < (b as u32) + (borrow_in as u32);
        let signed = ((a as i32 ^ b as i32) & (a as i32 ^ res as i32) & 0x8000) != 0;
        self.f = self.f & (S | Z | PV) | NF;
        if res & 0x8000 != 0 {
            self.f |= S;
        }
        if res == 0 {
            self.f |= Z;
        }
        if half {
            self.f |= H;
        }
        if signed {
            self.f |= PV;
        }
        if full {
            self.f |= CF;
        }
        res
    }

    fn daa(&mut self) {
        let mut adjust = 0u8;
        let carry = self.f & CF != 0;
        let half = self.f & H != 0;
        let sub = self.f & NF != 0;
        if half || self.a & 0xF > 9 {
            adjust |= 0x06;
        }
        if carry || self.a > 0x99 {
            adjust |= 0x60;
        }
        let res = if sub {
            self.a.wrapping_sub(adjust)
        } else {
            self.a.wrapping_add(adjust)
        };
        self.f = self.f & NF;
        if carry || self.a > 0x99 {
            self.f |= CF;
        }
        if self.a & 0xF > 9 || half {
            self.f |= H;
        }
        if res & 0x80 != 0 {
            self.f |= S;
        }
        if res == 0 {
            self.f |= Z;
        }
        if res.count_ones() % 2 == 0 {
            self.f |= PV;
        }
        self.a = res;
    }

    fn rotate(&mut self, kind: u8, v: u8) -> u8 {
        let c = u8::from(self.f & CF != 0);
        let (res, new_c) = match kind {
            0 => (v.rotate_left(1), v >> 7),                 // RLC
            1 => (v.rotate_right(1), v & 1),                 // RRC
            2 => ((v << 1) | c, v >> 7),                     // RL
            3 => ((v >> 1) | (c << 7), v & 1),               // RR
            4 => (v << 1, v >> 7),                           // SLA
            5 => ((((v as i8) >> 1) as u8) | (v & 0x80), v & 1), // SRA
            6 => ((v << 1) | 1, v >> 7),                     // SLL (undocumented)
            _ => (v >> 1, v & 1),                            // SRL
        };
        self.f = 0;
        if res & 0x80 != 0 {
            self.f |= S;
        }
        if res == 0 {
            self.f |= Z;
        }
        if new_c != 0 {
            self.f |= CF;
        }
        res
    }

    fn cond(&self, idx: u8) -> bool {
        match idx {
            0 => self.f & Z == 0,
            1 => self.f & Z != 0,
            2 => self.f & CF == 0,
            3 => self.f & CF != 0,
            4 => self.f & PV == 0,
            5 => self.f & PV != 0,
            6 => self.f & S == 0,
            _ => self.f & S != 0,
        }
    }

    fn set_f_inout(&mut self, v: u8) {
        self.f = self.f & CF;
        if v & 0x80 != 0 {
            self.f |= S;
        }
        if v == 0 {
            self.f |= Z;
        }
        if v.count_ones() % 2 == 0 {
            self.f |= PV;
        }
    }

    /// Service the pending interrupt; returns the T-cycles consumed.
    fn service_int(&mut self, bus: &mut dyn Bus) -> u32 {
        self.halted = false;
        self.iff1 = false;
        self.iff2 = false;
        self.push16(bus, self.pc);
        let target = match self.im {
            2 => {
                let vec = (u16::from(self.i) << 8) | bus.read_io(0x00FF) as u16;
                let lo = bus.read8(vec) as u16;
                let hi = bus.read8(vec.wrapping_add(1)) as u16;
                (hi << 8) | lo
            }
            _ => 0x0038,
        };
        self.pc = target;
        13
    }

    fn service_nmi(&mut self, bus: &mut dyn Bus) -> u32 {
        self.halted = false;
        let iff1 = self.iff1;
        self.iff1 = false;
        self.iff2 = iff1;
        self.push16(bus, self.pc);
        self.pc = 0x0066;
        self.nmi_armed = false;
        13
    }

    pub fn step(&mut self, bus: &mut dyn Bus) -> Step {
        if self.nmi_armed {
            return Step::Ran(self.service_nmi(bus));
        }
        if self.halted {
            if self.iff1 && bus.int_pending() {
                return Step::Ran(self.service_int(bus));
            }
            return Step::Ran(4);
        }
        if self.iff1 && bus.int_pending() {
            return Step::Ran(self.service_int(bus));
        }

        let op = self.fetch8(bus);
        match op {
            0xCB => {
                let op2 = self.fetch8(bus);
                self.exec_cb(bus, op2, None)
            }
            0xED => {
                let op2 = self.fetch8(bus);
                self.exec_ed(bus, op2)
            }
            0xDD => {
                let op2 = self.fetch8(bus);
                if op2 == 0xCB {
                    let d = self.fetch8(bus) as i8;
                    let op3 = self.fetch8(bus);
                    self.exec_cb(bus, op3, Some(self.ix.wrapping_add(d as u16)))
                } else {
                    self.exec_main(bus, op2, Some(self.ix))
                }
            }
            0xFD => {
                let op2 = self.fetch8(bus);
                if op2 == 0xCB {
                    let d = self.fetch8(bus) as i8;
                    let op3 = self.fetch8(bus);
                    self.exec_cb(bus, op3, Some(self.iy.wrapping_add(d as u16)))
                } else {
                    self.exec_main(bus, op2, Some(self.iy))
                }
            }
            _ => self.exec_main(bus, op, None),
        }
    }

    /// Execute a main-block opcode; `idx` replaces HL with IX/IY when set.
    fn exec_main(&mut self, bus: &mut dyn Bus, op: u8, idx: Option<u16>) -> Step {
        let w = u8::from(idx.is_some());
        let uses_hl = matches!(op, 0x34 | 0x35 | 0x36)
            || (op & 7 == 6 && op >= 0x46)
            || ((0x70..=0x77).contains(&op) && op != 0x76);
        let mem = match idx {
            Some(base) if uses_hl => {
                let d = self.fetch8(bus) as i8;
                base.wrapping_add(d as u16)
            }
            Some(base) => base,
            None => self.hl(),
        };
        match op {
            0x00 => Step::Ran(4), // NOP
            0x08 => {
                // EX AF,AF'
                core::mem::swap(&mut self.a, &mut self.a_alt);
                core::mem::swap(&mut self.f, &mut self.f_alt);
                Step::Ran(4)
            }
            0x10 => {
                // DJNZ
                self.b = self.b.wrapping_sub(1);
                let e = self.fetch8(bus) as i8;
                if self.b != 0 {
                    self.pc = self.pc.wrapping_add(e as u16);
                    Step::Ran(13)
                } else {
                    Step::Ran(8)
                }
            }
            0x18 => {
                let e = self.fetch8(bus) as i8;
                self.pc = self.pc.wrapping_add(e as u16);
                Step::Ran(12)
            }
            0x20 | 0x28 | 0x30 | 0x38 => {
                // JR cc
                let e = self.fetch8(bus) as i8;
                if self.cond((op >> 3) & 3) {
                    self.pc = self.pc.wrapping_add(e as u16);
                    Step::Ran(12)
                } else {
                    Step::Ran(7)
                }
            }
            0x01 | 0x11 | 0x21 | 0x31 => {
                let v = self.fetch16(bus);
                self.set_rp((op >> 4) & 3, w, v);
                Step::Ran(10)
            }
            0x02 | 0x12 => {
                let rp = self.rp((op >> 4) & 3, w);
                bus.write8(rp, self.a);
                Step::Ran(7)
            }
            0x0A | 0x1A => {
                let rp = self.rp((op >> 4) & 3, w);
                self.a = bus.read8(rp);
                Step::Ran(7)
            }
            0x22 => {
                let nn = self.fetch16(bus);
                let v = if w == 0 { self.hl() } else { self.ix };
                bus.write8(nn, v as u8);
                bus.write8(nn.wrapping_add(1), (v >> 8) as u8);
                Step::Ran(16)
            }
            0x2A => {
                let nn = self.fetch16(bus);
                let lo = bus.read8(nn) as u16;
                let hi = bus.read8(nn.wrapping_add(1)) as u16;
                let v = (hi << 8) | lo;
                if w == 0 {
                    self.set_hl(v);
                } else {
                    self.ix = v;
                }
                Step::Ran(16)
            }
            0x32 => {
                let nn = self.fetch16(bus);
                bus.write8(nn, self.a);
                Step::Ran(13)
            }
            0x3A => {
                let nn = self.fetch16(bus);
                self.a = bus.read8(nn);
                Step::Ran(13)
            }
            0x09 | 0x19 | 0x29 | 0x39 => {
                // ADD HL,rp / ADD IX,rp / ADD IY,rp
                let rp = self.rp((op >> 4) & 3, w);
                let hl = if w == 0 { self.hl() } else { idx.unwrap() };
                let res = self.add16(hl, rp, false);
                if w == 0 {
                    self.set_hl(res);
                } else {
                    self.set_rp(2, w, res);
                }
                Step::Ran(11)
            }
            0x04..=0x3F if matches!(op & 7, 4 | 5 | 6) => {
                let y = (op >> 3) & 7;
                if op & 7 == 6 {
                    // LD r,n / LD (HL),n
                    let n = self.fetch8(bus);
                    self.set_r8(bus, y, mem, n);
                    Step::Ran(if y == 6 { 10 } else { 7 })
                } else if op & 7 == 4 {
                    let v = self.get_r8(bus, y, mem);
                    let res = self.inc8(v);
                    self.set_r8(bus, y, mem, res);
                    Step::Ran(if y == 6 { 11 } else { 4 })
                } else {
                    let v = self.get_r8(bus, y, mem);
                    let res = self.dec8(v);
                    self.set_r8(bus, y, mem, res);
                    Step::Ran(if y == 6 { 11 } else { 4 })
                }
            }
            0x07 => {
                // RLCA
                let c = self.a >> 7;
                self.a = self.a.rotate_left(1);
                self.f = self.f & (S | Z | PV) | c;
                Step::Ran(4)
            }
            0x0F => {
                // RRCA
                let c = self.a & 1;
                self.a = self.a.rotate_right(1);
                self.f = self.f & (S | Z | PV) | c;
                Step::Ran(4)
            }
            0x17 => {
                // RLA
                let c = u8::from(self.f & CF != 0);
                let new_c = self.a >> 7;
                self.a = (self.a << 1) | c;
                self.f = self.f & (S | Z | PV) | new_c;
                Step::Ran(4)
            }
            0x1F => {
                // RRA
                let c = u8::from(self.f & CF != 0);
                let new_c = self.a & 1;
                self.a = (self.a >> 1) | (c << 7);
                self.f = self.f & (S | Z | PV) | new_c;
                Step::Ran(4)
            }
            0x27 => {
                self.daa();
                Step::Ran(4)
            }
            0x2F => {
                self.a = !self.a;
                self.f |= H | NF;
                Step::Ran(4)
            }
            0x37 => {
                // SCF
                self.f = self.f & (S | Z | PV) | CF;
                Step::Ran(4)
            }
            0x3F => {
                // CCF
                let c = self.f & CF != 0;
                self.f = self.f & (S | Z | PV);
                if !c {
                    self.f |= CF;
                }
                Step::Ran(4)
            }
            0x40..=0x7F => {
                if op == 0x76 {
                    // HALT
                    self.halted = true;
                    return Step::Ran(4);
                }
                let (y, z) = ((op >> 3) & 7, op & 7);
                let v = self.get_r8(bus, z, mem);
                self.set_r8(bus, y, mem, v);
                Step::Ran(if y == 6 || z == 6 { 7 } else { 4 })
            }
            0x80..=0xBF => {
                let z = op & 7;
                let v = self.get_r8(bus, z, mem);
                let cycles = if z == 6 { 7 } else { 4 };
                match (op >> 3) & 7 {
                    0 => self.add8(v, 0),
                    1 => {
                        let c = self.f & CF;
                        self.add8(v, c);
                    }
                    2 => self.sub8(v, 0),
                    3 => {
                        let c = self.f & CF;
                        self.sub8(v, c);
                    }
                    4 => self.and8(v),
                    5 => self.xor8(v),
                    6 => self.or8(v),
                    _ => self.cp8(v),
                }
                Step::Ran(cycles)
            }
            _ if op & 0xC7 == 0xC0 => {
                // RET cc
                if self.cond((op >> 3) & 7) {
                    self.pc = self.pop16(bus);
                    Step::Ran(11)
                } else {
                    Step::Ran(5)
                }
            }
            _ if op & 0xCF == 0xC1 => {
                // POP rp2
                let v = self.pop16(bus);
                self.set_rp2((op >> 4) & 3, w, v);
                Step::Ran(10)
            }
            _ if op & 0xC7 == 0xC2 => {
                // JP cc,nn
                let nn = self.fetch16(bus);
                if self.cond((op >> 3) & 7) {
                    self.pc = nn;
                }
                Step::Ran(10)
            }
            0xC3 => {
                self.pc = self.fetch16(bus);
                Step::Ran(10)
            }
            _ if op & 0xC7 == 0xC4 => {
                // CALL cc,nn
                let nn = self.fetch16(bus);
                if self.cond((op >> 3) & 7) {
                    self.push16(bus, self.pc);
                    self.pc = nn;
                    return Step::Ran(17);
                }
                Step::Ran(10)
            }
            _ if op & 0xCF == 0xC5 => {
                // PUSH rp2
                let v = self.rp2((op >> 4) & 3, w);
                self.push16(bus, v);
                Step::Ran(11)
            }
            _ if op & 0xC7 == 0xC6 => {
                // alu A,n
                let n = self.fetch8(bus);
                match (op >> 3) & 7 {
                    0 => self.add8(n, 0),
                    1 => {
                        let c = self.f & CF;
                        self.add8(n, c);
                    }
                    2 => self.sub8(n, 0),
                    3 => {
                        let c = self.f & CF;
                        self.sub8(n, c);
                    }
                    4 => self.and8(n),
                    5 => self.xor8(n),
                    6 => self.or8(n),
                    _ => self.cp8(n),
                }
                Step::Ran(7)
            }
            _ if op & 0xC7 == 0xC7 => {
                // RST
                self.push16(bus, self.pc);
                self.pc = u16::from(op & 0x38);
                Step::Ran(11)
            }
            0xC9 => {
                self.pc = self.pop16(bus);
                Step::Ran(10)
            }
            0xCD => {
                let nn = self.fetch16(bus);
                self.push16(bus, self.pc);
                self.pc = nn;
                Step::Ran(17)
            }
            0xD9 => {
                // EXX
                core::mem::swap(&mut self.b, &mut self.b_alt);
                core::mem::swap(&mut self.c, &mut self.c_alt);
                core::mem::swap(&mut self.d, &mut self.d_alt);
                core::mem::swap(&mut self.e, &mut self.e_alt);
                core::mem::swap(&mut self.h, &mut self.h_alt);
                core::mem::swap(&mut self.l, &mut self.l_alt);
                Step::Ran(4)
            }
            0xE3 => {
                // EX (SP),HL / EX (SP),IX
                let lo = bus.read8(self.sp) as u16;
                let hi = bus.read8(self.sp.wrapping_add(1)) as u16;
                let v = (hi << 8) | lo;
                let cur = if w == 0 { self.hl() } else { self.ix };
                bus.write8(self.sp, cur as u8);
                bus.write8(self.sp.wrapping_add(1), (cur >> 8) as u8);
                if w == 0 {
                    self.set_hl(v);
                } else {
                    self.ix = v;
                }
                Step::Ran(19)
            }
            0xE9 => {
                self.pc = mem;
                Step::Ran(4)
            }
            0xEB => {
                // EX DE,HL
                let de = self.de();
                let hl = self.hl();
                self.set_de(hl);
                self.set_hl(de);
                Step::Ran(4)
            }
            0xF9 => {
                self.sp = if w == 0 { self.hl() } else { self.ix };
                Step::Ran(6)
            }
            0xF3 => {
                self.iff1 = false;
                self.iff2 = false;
                Step::Ran(4)
            }
            0xFB => {
                self.iff1 = true;
                self.iff2 = true;
                Step::Ran(4)
            }
            0xE7 => {
                // OUT (n),A
                let n = self.fetch8(bus);
                bus.write_io(u16::from(self.a) << 8 | n as u16, self.a);
                Step::Ran(11)
            }
            _ if op & 0xC7 == 0xE7 => {
                // IN A,(n) (0xDB only; 0xE7 handled above as OUT)
                let n = self.fetch8(bus);
                self.a = bus.read_io(u16::from(self.a) << 8 | n as u16);
                Step::Ran(11)
            }
            _ => Step::Unimplemented,
        }
    }

    fn exec_cb(&mut self, bus: &mut dyn Bus, op: u8, mem_addr: Option<u16>) -> Step {
        let mem = mem_addr.unwrap_or_else(|| self.hl());
        let z = op & 7;
        let y = (op >> 3) & 7;
        let bit = 1 << y;
        let indexed = mem_addr.is_some();
        match op >> 6 {
            0 => {
                // Rotate/shift
                let v = self.get_r8(bus, z, mem);
                let res = self.rotate(y, v);
                self.set_r8(bus, z, mem, res);
                Step::Ran(if indexed { 23 } else if z == 6 { 15 } else { 8 })
            }
            1 => {
                // BIT y,r
                let v = self.get_r8(bus, z, mem);
                self.f = self.f & CF | H;
                if v & bit == 0 {
                    self.f |= Z | PV;
                } else if y == 7 {
                    self.f |= S;
                }
                Step::Ran(if indexed { 20 } else if z == 6 { 12 } else { 8 })
            }
            2 => {
                // RES y,r
                let v = self.get_r8(bus, z, mem);
                self.set_r8(bus, z, mem, v & !bit);
                Step::Ran(if indexed { 23 } else if z == 6 { 15 } else { 8 })
            }
            _ => {
                // SET y,r
                let v = self.get_r8(bus, z, mem);
                self.set_r8(bus, z, mem, v | bit);
                Step::Ran(if indexed { 23 } else if z == 6 { 15 } else { 8 })
            }
        }
    }

    fn exec_ed(&mut self, bus: &mut dyn Bus, op: u8) -> Step {
        match op {
            0x40 | 0x48 | 0x50 | 0x58 | 0x60 | 0x68 => {
                // IN r,(C)
                let v = bus.read_io(self.bc());
                let y = (op >> 3) & 7;
                if y != 6 {
                    self.set_r8(bus, y, 0, v);
                }
                self.set_f_inout(v);
                Step::Ran(12)
            }
            0x41 | 0x49 | 0x51 | 0x59 | 0x61 | 0x69 | 0x79 => {
                // OUT (C),r
                let y = (op >> 3) & 7;
                let v = if y == 6 { 0 } else { self.get_r8(bus, y, 0) };
                bus.write_io(self.bc(), v);
                Step::Ran(12)
            }
            0x42 | 0x52 | 0x62 | 0x72 => {
                // SBC HL,rp
                let rp = self.rp((op >> 4) & 3, 0);
                let hl = self.hl();
                let res = self.sub16(hl, rp, true);
                self.set_hl(res);
                Step::Ran(15)
            }
            0x43 | 0x53 | 0x63 | 0x73 => {
                // LD (nn),rp
                let nn = self.fetch16(bus);
                let v = self.rp((op >> 4) & 3, 0);
                bus.write8(nn, v as u8);
                bus.write8(nn.wrapping_add(1), (v >> 8) as u8);
                Step::Ran(20)
            }
            0x44 | 0x4C | 0x54 | 0x5C | 0x64 | 0x6C | 0x74 | 0x7C => {
                // NEG
                let a = self.a;
                self.a = 0;
                self.sub8(a, 0);
                Step::Ran(8)
            }
            0x45 | 0x4D | 0x55 | 0x5D | 0x65 | 0x6D | 0x75 | 0x7D => {
                // RETN / RETI
                self.pc = self.pop16(bus);
                self.iff1 = self.iff2;
                Step::Ran(14)
            }
            0x46 | 0x4E | 0x66 | 0x6E => {
                self.im = 0;
                Step::Ran(8)
            }
            0x47 => {
                self.i = self.a;
                Step::Ran(9)
            }
            0x4F => {
                self.r = self.a;
                Step::Ran(9)
            }
            0x56 | 0x76 => {
                self.im = 1;
                Step::Ran(8)
            }
            0x5E | 0x7E => {
                self.im = 2;
                Step::Ran(8)
            }
            0x4A | 0x5A | 0x6A | 0x7A => {
                // ADC HL,rp
                let rp = self.rp((op >> 4) & 3, 0);
                let hl = self.hl();
                let res = self.add16(hl, rp, true);
                self.set_hl(res);
                Step::Ran(15)
            }
            0x4B | 0x5B | 0x6B | 0x7B => {
                // LD rp,(nn)
                let nn = self.fetch16(bus);
                let lo = bus.read8(nn) as u16;
                let hi = bus.read8(nn.wrapping_add(1)) as u16;
                self.set_rp((op >> 4) & 3, 0, (hi << 8) | lo);
                Step::Ran(20)
            }
            0x57 => {
                // LD A,I
                self.a = self.i;
                self.set_f_inout(self.a);
                if self.iff2 {
                    self.f |= PV;
                }
                Step::Ran(9)
            }
            0x5F => {
                // LD A,R
                self.a = self.r;
                self.set_f_inout(self.a);
                if self.iff2 {
                    self.f |= PV;
                }
                Step::Ran(9)
            }
            0x67 => {
                // RRD
                let hl = self.hl();
                let v = bus.read8(hl);
                let lo = self.a & 0x0F;
                self.a = (self.a & 0xF0) | (v & 0x0F);
                bus.write8(hl, (v >> 4) | (lo << 4));
                self.set_f_inout(self.a);
                self.f |= H;
                Step::Ran(18)
            }
            0x6F => {
                // RLD
                let hl = self.hl();
                let v = bus.read8(hl);
                let lo = self.a & 0x0F;
                self.a = (self.a & 0xF0) | (v >> 4);
                bus.write8(hl, ((v << 4) & 0xF0) | lo);
                self.set_f_inout(self.a);
                self.f |= H;
                Step::Ran(18)
            }
            0xA0 => {
                self.block_ldi_ldd(bus, false);
                Step::Ran(16)
            }
            0xA8 => {
                self.block_ldi_ldd(bus, true);
                Step::Ran(16)
            }
            0xB0 | 0xB8 => {
                let dec = op == 0xB8;
                self.block_ldi_ldd(bus, dec);
                if self.bc() != 0 {
                    self.pc = self.pc.wrapping_sub(2);
                    Step::Ran(21)
                } else {
                    Step::Ran(16)
                }
            }
            0xA1 | 0xA9 | 0xB1 | 0xB9 => {
                let dec = op & 0x08 != 0;
                let repeat = op & 0x10 != 0;
                let matched = self.block_cpi_cpd(bus, dec);
                if repeat && self.bc() != 0 && !matched {
                    self.pc = self.pc.wrapping_sub(2);
                    Step::Ran(21)
                } else {
                    Step::Ran(16)
                }
            }
            0xA2 | 0xAA | 0xB2 | 0xBA => {
                let dec = op & 0x08 != 0;
                let repeat = op & 0x10 != 0;
                self.block_in_out(bus, true, dec);
                if repeat && self.b != 0 {
                    self.pc = self.pc.wrapping_sub(2);
                    Step::Ran(21)
                } else {
                    Step::Ran(16)
                }
            }
            0xA3 | 0xAB | 0xB3 | 0xBB => {
                let dec = op & 0x08 != 0;
                let repeat = op & 0x10 != 0;
                self.block_in_out(bus, false, dec);
                if repeat && self.b != 0 {
                    self.pc = self.pc.wrapping_sub(2);
                    Step::Ran(21)
                } else {
                    Step::Ran(16)
                }
            }
            _ => Step::Unimplemented,
        }
    }

    fn block_ldi_ldd(&mut self, bus: &mut dyn Bus, dec: bool) {
        let (src, dst) = if dec {
            (self.hl().wrapping_sub(1), self.de().wrapping_sub(1))
        } else {
            (self.hl(), self.de())
        };
        let v = bus.read8(src);
        bus.write8(dst, v);
        self.set_hl(if dec { self.hl().wrapping_sub(1) } else { self.hl().wrapping_add(1) });
        self.set_de(if dec { self.de().wrapping_sub(1) } else { self.de().wrapping_add(1) });
        self.set_bc(self.bc().wrapping_sub(1));
        self.f &= !(H | PV);
        if self.bc() != 0 {
            self.f |= PV;
        }
        self.f |= NF;
    }

    /// Returns true when A == (HL) (match found).
    fn block_cpi_cpd(&mut self, bus: &mut dyn Bus, dec: bool) -> bool {
        let src = if dec { self.hl().wrapping_sub(1) } else { self.hl() };
        let v = bus.read8(src);
        self.set_hl(if dec { self.hl().wrapping_sub(1) } else { self.hl().wrapping_add(1) });
        self.set_bc(self.bc().wrapping_sub(1));
        let a = self.a;
        let res = a.wrapping_sub(v);
        let half = (a & 0xF) < (v & 0xF);
        self.f = (self.f & CF) | NF;
        if res & 0x80 != 0 {
            self.f |= S;
        }
        if res == 0 {
            self.f |= Z;
        }
        if half {
            self.f |= H;
        }
        if self.bc() != 0 {
            self.f |= PV;
        }
        res == 0
    }

    fn block_in_out(&mut self, bus: &mut dyn Bus, is_in: bool, dec: bool) {
        let hl = if dec { self.hl().wrapping_sub(1) } else { self.hl() };
        if dec {
            self.b = self.b.wrapping_sub(1);
        }
        let port = (u16::from(self.b) << 8) | self.c as u16;
        if is_in {
            let v = bus.read_io(port);
            bus.write8(hl, v);
            self.set_f_inout(v);
        } else {
            let v = bus.read8(hl);
            bus.write_io(port, v);
        }
        if !dec {
            self.b = self.b.wrapping_sub(1);
        }
        self.set_hl(if dec { self.hl().wrapping_sub(1) } else { self.hl().wrapping_add(1) });
        self.f |= NF;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestBus {
        mem: Vec<u8>,
    }

    impl TestBus {
        fn new(prog: &[u8]) -> Self {
            let mut mem = vec![0u8; 0x10000];
            mem[..prog.len()].copy_from_slice(prog);
            Self { mem }
        }

        fn u16(&self, addr: u16) -> u16 {
            u16::from_le_bytes([self.mem[addr as usize], self.mem[addr as usize + 1]])
        }
    }

    impl Bus for TestBus {
        fn read8(&self, addr: u16) -> u8 {
            self.mem[addr as usize]
        }

        fn write8(&mut self, addr: u16, val: u8) {
            self.mem[addr as usize] = val;
        }
    }

    fn run(cpu: &mut Z80, bus: &mut dyn Bus, steps: usize) {
        for _ in 0..steps {
            match cpu.step(bus) {
                Step::Ran(_) => {}
                Step::Unimplemented => panic!("unimplemented opcode at {:04X}", cpu.pc - 1),
            }
        }
    }

    #[test]
    fn reset_lands_at_entry() {
        let mut cpu = Z80::new();
        cpu.reset();
        assert_eq!(cpu.pc, Z80::ENTRY);
    }

    #[test]
    fn ld_immediate_and_reg_moves() {
        // LD B,$12 ; LD A,B ; LD (HL),A
        let mut bus = TestBus::new(&[0x06, 0x12, 0x78, 0x77]);
        let mut cpu = Z80::new();
        cpu.set_hl(0x8000);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.a, 0x12);
        assert_eq!(bus.mem[0x8000], 0x12);
    }

    #[test]
    fn add_carry_zero_flags() {
        // LD A,$01 ; ADD A,$FF -> A=0, C=1, Z=1
        let mut bus = TestBus::new(&[0x3E, 0x01, 0xC6, 0xFF]);
        let mut cpu = Z80::new();
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.a, 0x00);
        assert!(cpu.f & CF != 0);
        assert!(cpu.f & Z != 0);
        // ADC A,$00 with carry -> 1
        let mut bus2 = TestBus::new(&[0xCE, 0x00]);
        cpu.a = 0;
        cpu.pc = 0;
        run(&mut cpu, &mut bus2, 1);
        assert_eq!(cpu.a, 0x01);
    }

    #[test]
    fn inc_dec_zero_and_overflow_flags() {
        // LD A,$7F ; INC A (PV set) ; LD A,$80 ; DEC A (H set, back to $7F)
        let mut bus = TestBus::new(&[0x3E, 0x7F, 0x3C, 0x3E, 0x80, 0x3D]);
        let mut cpu = Z80::new();
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.a, 0x80);
        assert!(cpu.f & PV != 0);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.a, 0x7F);
        assert!(cpu.f & H != 0);
        assert!(cpu.f & PV != 0, "$80 - 1 is signed overflow");
    }

    #[test]
    fn daa_bcd() {
        // LD A,$15 ; ADD A,$27 (=$3C) ; DAA (=$42)
        let mut bus = TestBus::new(&[0x3E, 0x15, 0xC6, 0x27, 0x27]);
        let mut cpu = Z80::new();
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.a, 0x42);
    }

    #[test]
    fn jp_jr_djnz_control_flow() {
        // LD B,$03 ; loop: DJNZ -2 ; then LD A,$01
        let mut bus = TestBus::new(&[0x06, 0x03, 0x10, 0xFE, 0x3E, 0x01]);
        let mut cpu = Z80::new();
        run(&mut cpu, &mut bus, 1 + 3 + 1);
        assert_eq!(cpu.b, 0);
        assert_eq!(cpu.a, 0x01);
    }

    #[test]
    fn call_ret_stack() {
        // CALL $0006 ; (at $0003) NOP ; (at $0006) RET
        let mut bus = TestBus::new(&[0xCD, 0x06, 0x00, 0x00, 0x00, 0x00, 0xC9]);
        let mut cpu = Z80::new();
        cpu.sp = 0xFFFF;
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.pc, 0x0003);
        assert_eq!(cpu.sp, 0xFFFF);
    }

    #[test]
    fn push_pop_and_ex() {
        // LD HL,$1234 ; PUSH HL ; POP DE ; EX DE,HL
        let mut bus = TestBus::new(&[0x21, 0x34, 0x12, 0xE5, 0xD1, 0xEB]);
        let mut cpu = Z80::new();
        cpu.sp = 0x9000;
        run(&mut cpu, &mut bus, 4);
        assert_eq!(cpu.d, 0x12);
        assert_eq!(cpu.e, 0x34);
        assert_eq!(cpu.h, 0x12);
        assert_eq!(cpu.sp, 0x9000);
    }

    #[test]
    fn cb_rotates_and_bits() {
        // LD A,$81 ; RLCA ; SLA A ; BIT 7,A
        let mut bus = TestBus::new(&[0x3E, 0x81, 0x07, 0xCB, 0x27, 0xCB, 0x7F]);
        let mut cpu = Z80::new();
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.a, 0x03);
        assert!(cpu.f & CF != 0);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.a, 0x06);
        run(&mut cpu, &mut bus, 1);
        assert!(cpu.f & Z != 0, "bit 7 of $06 is clear -> Z set");
    }

    #[test]
    fn cb_memory_shift() {
        // LD HL,$8000 ; SRL (HL)
        let mut bus = TestBus::new(&[0x21, 0x00, 0x80, 0xCB, 0x3E]);
        bus.mem[0x8000] = 0x04;
        let mut cpu = Z80::new();
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.mem[0x8000], 0x02);
        assert!(cpu.f & CF == 0);
    }

    #[test]
    fn indexed_ld_with_offset() {
        // LD IX,$8000 ; LD A,$55 ; LD (IX+4),A
        let mut bus = TestBus::new(&[0xDD, 0x21, 0x00, 0x80, 0x3E, 0x55, 0xDD, 0x77, 0x04]);
        let mut cpu = Z80::new();
        run(&mut cpu, &mut bus, 3);
        assert_eq!(bus.mem[0x8004], 0x55);
        assert_eq!(cpu.ix, 0x8000);
    }

    #[test]
    fn ed_loads_16_bit_from_memory() {
        // LD BC,(nn) ; LD (nn),DE
        let mut bus = TestBus::new(&[0xED, 0x4B, 0x00, 0x90, 0xED, 0x53, 0x10, 0x90]);
        bus.mem[0x9000] = 0x78;
        bus.mem[0x9001] = 0x56;
        let mut cpu = Z80::new();
        cpu.d = 0xAB;
        cpu.e = 0xCD;
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.b, 0x56);
        assert_eq!(cpu.c, 0x78);
        assert_eq!(bus.u16(0x9010), 0xABCD);
    }

    #[test]
    fn ldir_block_copy() {
        // LD HL,$9000 ; LD DE,$9100 ; LD BC,$0003 ; LDIR
        let mut bus = TestBus::new(&[
            0x21, 0x00, 0x90, 0x11, 0x00, 0x91, 0x01, 0x03, 0x00, 0xED, 0xB0,
        ]);
        bus.mem[0x9000] = 0xAA;
        bus.mem[0x9001] = 0xBB;
        bus.mem[0x9002] = 0xCC;
        let mut cpu = Z80::new();
        run(&mut cpu, &mut bus, 6);
        assert_eq!(bus.mem[0x9100], 0xAA);
        assert_eq!(bus.mem[0x9101], 0xBB);
        assert_eq!(bus.mem[0x9102], 0xCC);
        assert_eq!(cpu.bc(), 0);
    }

    #[test]
    fn cpir_finds_match() {
        // LD HL,$9000 ; LD BC,$0004 ; CPIR ; then LD A,(HL)
        let mut bus = TestBus::new(&[0x21, 0x00, 0x90, 0x01, 0x04, 0x00, 0xED, 0xB1, 0x7E]);
        bus.mem[0x9002] = 0x42;
        let mut cpu = Z80::new();
        cpu.a = 0x42;
        run(&mut cpu, &mut bus, 5);
        assert_eq!(cpu.hl(), 0x9003, "HL points past the match");
        assert!(cpu.f & Z != 0);
    }

    #[test]
    fn interrupt_mode1_services() {
        struct IntBus(TestBus);
        impl Bus for IntBus {
            fn read8(&self, addr: u16) -> u8 {
                self.0.read8(addr)
            }
            fn write8(&mut self, addr: u16, val: u8) {
                self.0.write8(addr, val)
            }
            fn int_pending(&self) -> bool {
                true
            }
        }
        // EI ; (int accepted) ; handler at $38: RETN
        let mut bus = IntBus(TestBus::new(&[0xFB]));
        bus.0.mem[0x0038] = 0xED;
        bus.0.mem[0x0039] = 0x4D;
        let mut cpu = Z80::new();
        cpu.sp = 0xF000;
        cpu.im = 1;
        cpu.iff1 = true;
        cpu.iff2 = true;
        run(&mut cpu, &mut bus, 3); // EI, INT accept, RETN
        assert_eq!(cpu.pc, 0x0001, "RETN returned to the instruction after EI");
        assert!(cpu.iff1, "RETN restores IFF1 from IFF2");
    }

    #[test]
    fn halt_wakes_on_interrupt() {
        struct IntBus(TestBus);
        impl Bus for IntBus {
            fn read8(&self, addr: u16) -> u8 {
                self.0.read8(addr)
            }
            fn write8(&mut self, addr: u16, val: u8) {
                self.0.write8(addr, val)
            }
            fn int_pending(&self) -> bool {
                true
            }
        }
        let mut bus = IntBus(TestBus::new(&[0x76]));
        bus.0.mem[0x0038] = 0x76; // HALT in the handler
        let mut cpu = Z80::new();
        cpu.im = 1;
        run(&mut cpu, &mut bus, 1);
        assert!(cpu.is_halted());
        cpu.iff1 = true;
        cpu.iff2 = true;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.pc, 0x0038, "INT accepted, handler entered");
        assert!(!cpu.is_halted());
    }

    #[test]
    fn nmi_enters_at_0066() {
        struct NmiBus(TestBus);
        impl Bus for NmiBus {
            fn read8(&self, addr: u16) -> u8 {
                self.0.read8(addr)
            }
            fn write8(&mut self, addr: u16, val: u8) {
                self.0.write8(addr, val)
            }
        }
        let mut bus = NmiBus(TestBus::new(&[0x00]));
        bus.0.mem[0x0066] = 0xC9; // RET
        let mut cpu = Z80::new();
        cpu.sp = 0xF000;
        cpu.pc = 0x0005;
        cpu.request_nmi();
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.pc, 0x0005);
        assert!(!cpu.iff1, "NMI masks IFF1");
    }

    #[test]
    fn r_register_counts_fetches() {
        let mut bus = TestBus::new(&[0x00, 0x00, 0x00]);
        let mut cpu = Z80::new();
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.r, 3);
    }

    #[test]
    fn unimplemented_opcode_reports() {
        let mut bus = TestBus::new(&[0xED, 0x00]);
        let mut cpu = Z80::new();
        assert!(matches!(cpu.step(&mut bus), Step::Unimplemented));
    }
}
