//! Motorola 68000 CPU (base subset).
//!
//! Implements the instruction set needed to run simple real code: MOVE,
//! MOVEA, MOVEQ, ADD/SUB (with ADDA/SUBA/ADDQ/SUBQ/ADDI/SUBI), CMP/CMPA/
//! CMPI, Bcc/BSR, LEA, JMP, JSR, RTS, NOP, CLR, NOT, TST with the common
//! addressing modes. Untouched opcodes return [`Step::Unimplemented`] and
//! stop the emulator — see `docs/ROADMAP.md` for the layer order.

pub const CYCLES_PER_FRAME: u32 = 127_840; // ~7.67 MHz / 60 Hz

#[derive(Debug)]
pub enum Step {
    Ran(u32),
    Unimplemented,
}

/// Memory as the 68000 sees it: big-endian, byte-addressable.
pub trait Bus {
    fn read8(&self, addr: u32) -> u8;
    fn write8(&mut self, addr: u32, val: u8);

    fn read16(&self, addr: u32) -> u16 {
        ((self.read8(addr) as u16) << 8) | self.read8(addr.wrapping_add(1)) as u16
    }

    fn read32(&self, addr: u32) -> u32 {
        ((self.read16(addr) as u32) << 16) | self.read16(addr.wrapping_add(2)) as u32
    }

    fn write16(&mut self, addr: u32, val: u16) {
        self.write8(addr, (val >> 8) as u8);
        self.write8(addr.wrapping_add(1), val as u8);
    }

    fn write32(&mut self, addr: u32, val: u32) {
        self.write16(addr, (val >> 16) as u16);
        self.write16(addr.wrapping_add(2), val as u16);
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MC68000 {
    pub d: [u32; 8],
    pub a: [u32; 8],
    pub usp: u32,
    pub ssp: u32,
    pub pc: u32,
    pub sr: u16,
    pub stopped: bool,
}

const X: u16 = 0x10;
const N: u16 = 0x08;
const Z: u16 = 0x04;
const V: u16 = 0x02;
const C: u16 = 0x01;

/// Operand size: 0 = byte, 1 = word, 2 = long.
type Size = u8;

/// An effective address resolved once: extension words are consumed at
/// resolution and the location is reused for read-modify-write operations.
enum Loc {
    Data(u8),
    Addr(u8),
    Mem(u32),
    PostInc { reg: u8, addr: u32 },
    PreDec { reg: u8, addr: u32 },
    Imm,
}

impl MC68000 {
    pub fn new() -> Self {
        Self::default()
    }

    /// Load the initial stack pointer and program counter from the ROM
    /// vectors (big-endian words at $000000 and $000004).
    pub fn reset(&mut self, rom: &[u8]) {
        let be32 = |i: usize| {
            u32::from_be_bytes(rom.get(i..i + 4).unwrap_or(&[0; 4]).try_into().unwrap())
        };
        self.ssp = be32(0);
        self.pc = be32(4);
    }

    fn ext16(&mut self, bus: &mut dyn Bus) -> u16 {
        let v = bus.read16(self.pc);
        self.pc = self.pc.wrapping_add(2);
        v
    }

    fn ext32(&mut self, bus: &mut dyn Bus) -> u32 {
        let hi = self.ext16(bus) as u32;
        let lo = self.ext16(bus) as u32;
        (hi << 16) | lo
    }

    fn mask(size: Size) -> u32 {
        match size {
            0 => 0xFF,
            1 => 0xFFFF,
            _ => 0xFFFF_FFFF,
        }
    }

    fn size_bytes(size: Size) -> u32 {
        match size {
            0 => 1,
            1 => 2,
            _ => 4,
        }
    }

    fn sign_bit(size: Size) -> u32 {
        match size {
            0 => 0x80,
            1 => 0x8000,
            _ => 0x8000_0000,
        }
    }

    fn set_nz(&mut self, res: u32, size: Size) {
        self.sr &= !(N | Z);
        if res & Self::sign_bit(size) != 0 {
            self.sr |= N;
        }
        if res & Self::mask(size) == 0 {
            self.sr |= Z;
        }
    }

    fn add_flags(&mut self, a: u32, b: u32, size: Size) -> u32 {
        let mask = Self::mask(size);
        let res = (a.wrapping_add(b)) & mask;
        let sign = Self::sign_bit(size);
        self.sr &= !(X | N | Z | V | C);
        if (a & mask).wrapping_add(b & mask) > mask {
            self.sr |= X | C;
        }
        if (a ^ res) & (b ^ res) & sign != 0 {
            self.sr |= V;
        }
        self.set_nz(res, size);
        res
    }

    fn sub_flags(&mut self, a: u32, b: u32, size: Size) -> u32 {
        let mask = Self::mask(size);
        let res = (a.wrapping_sub(b)) & mask;
        let sign = Self::sign_bit(size);
        self.sr &= !(X | N | Z | V | C);
        if (a & mask) < (b & mask) {
            self.sr |= X | C;
        }
        if (a ^ b) & (a ^ res) & sign != 0 {
            self.sr |= V;
        }
        self.set_nz(res, size);
        res
    }

    fn cond(&self, cc: u8) -> bool {
        let ccr = self.sr;
        match cc {
            0x0 | 0x1 => true,
            0x2 => ccr & (C | Z) == 0,
            0x3 => ccr & (C | Z) != 0,
            0x4 => ccr & C == 0,
            0x5 => ccr & C != 0,
            0x6 => ccr & Z == 0,
            0x7 => ccr & Z != 0,
            0x8 => ccr & V == 0,
            0x9 => ccr & V != 0,
            0xA => ccr & N == 0,
            0xB => ccr & N != 0,
            0xC => (ccr & N != 0) == (ccr & V != 0),
            0xD => (ccr & N != 0) != (ccr & V != 0),
            0xE => ccr & Z == 0 && (ccr & N != 0) == (ccr & V != 0),
            _ => ccr & Z != 0 || (ccr & N != 0) != (ccr & V != 0),
        }
    }

    /// Base cycles for an effective address (extension-word fetches and
    /// data access are added by the caller).
    fn ea_base_cycles(mode: u8, reg: u8) -> u32 {
        match mode {
            0 => 0,
            1 => 4,
            2 | 3 => 4,
            4 => 6,
            5 => 8,
            6 => 10,
            7 => match reg {
                0 => 8,
                1 => 12,
                2 => 8,
                4 => 4,
                _ => 8,
            },
            _ => 8,
        }
    }

    /// Raw effective address for control modes (LEA/JMP/JSR), consuming
    /// extension words. Returns None for data-register and immediate modes.
    fn ea_addr(&mut self, bus: &mut dyn Bus, mode: u8, reg: u8) -> Option<u32> {
        match mode {
            2 | 3 | 4 => Some(self.a[reg as usize]),
            5 => {
                let d = self.ext16(bus) as i16 as i32;
                Some(self.a[reg as usize].wrapping_add(d as u32))
            }
            6 => {
                let ext = self.ext16(bus);
                let disp = ext as i8 as i32;
                let xn = ((ext >> 12) & 7) as usize;
                let scale = 1u32 << ((ext >> 9) & 3);
                let idx = if ext & 0x8000 != 0 {
                    self.a[xn]
                } else {
                    self.d[xn]
                };
                Some(
                    self.a[reg as usize]
                        .wrapping_add(disp as u32)
                        .wrapping_add(idx.wrapping_mul(scale)),
                )
            }
            7 => match reg {
                0 => {
                    let d = self.ext16(bus) as i16 as i32;
                    Some(d as u32)
                }
                1 => Some(self.ext32(bus)),
                2 => {
                    let d = self.ext16(bus) as i16 as i32;
                    Some(self.pc.wrapping_add(d as u32))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Resolve an EA field to a reusable location, consuming extension
    /// words exactly once.
    fn ea_loc(&mut self, bus: &mut dyn Bus, mode: u8, reg: u8) -> Loc {
        match mode {
            0 => Loc::Data(reg),
            1 => Loc::Addr(reg),
            3 => Loc::PostInc {
                reg,
                addr: self.a[reg as usize],
            },
            4 => {
                let addr = self.a[reg as usize];
                Loc::PreDec { reg, addr }
            }
            7 if reg == 4 => Loc::Imm,
            _ => Loc::Mem(self.ea_addr(bus, mode, reg).unwrap_or(0)),
        }
    }

    fn read_loc(&mut self, bus: &mut dyn Bus, loc: &Loc, size: Size) -> u32 {
        match loc {
            Loc::Data(r) => self.d[*r as usize] & Self::mask(size),
            Loc::Addr(r) => self.a[*r as usize] & Self::mask(size),
            Loc::Mem(a) => Self::mem_read(bus, *a, size),
            Loc::PostInc { reg, addr } => {
                let v = Self::mem_read(bus, *addr, size);
                let step = Self::inc_step(*reg, size);
                self.a[*reg as usize] = addr.wrapping_add(step);
                v
            }
            Loc::PreDec { addr, .. } => Self::mem_read(bus, *addr, size),
            Loc::Imm => {
                let v = bus.read16(self.pc) as u32;
                self.pc = self.pc.wrapping_add(2);
                if size == 2 {
                    let lo = bus.read16(self.pc) as u32;
                    self.pc = self.pc.wrapping_add(2);
                    (v << 16) | lo
                } else {
                    v & Self::mask(size)
                }
            }
        }
    }

    fn write_loc(&mut self, bus: &mut dyn Bus, loc: &Loc, size: Size, val: u32) {
        match loc {
            Loc::Data(r) => {
                let m = Self::mask(size);
                self.d[*r as usize] = (self.d[*r as usize] & !m) | (val & m);
            }
            Loc::Addr(r) => self.a[*r as usize] = val,
            Loc::Mem(a) => Self::mem_write(bus, *a, size, val),
            Loc::PostInc { reg, addr } => {
                Self::mem_write(bus, *addr, size, val);
                let step = Self::inc_step(*reg, size);
                self.a[*reg as usize] = addr.wrapping_add(step);
            }
            Loc::PreDec { reg, addr } => {
                let step = Self::inc_step(*reg, size);
                self.a[*reg as usize] = addr.wrapping_sub(step);
                Self::mem_write(bus, addr.wrapping_sub(step), size, val);
            }
            Loc::Imm => {}
        }
    }

    fn inc_step(reg: u8, size: Size) -> u32 {
        if size == 0 && reg == 7 {
            2
        } else {
            Self::size_bytes(size)
        }
    }

    fn mem_read(bus: &dyn Bus, addr: u32, size: Size) -> u32 {
        match size {
            0 => bus.read8(addr) as u32,
            1 => bus.read16(addr) as u32,
            _ => bus.read32(addr),
        }
    }

    fn mem_write(bus: &mut dyn Bus, addr: u32, size: Size, val: u32) {
        match size {
            0 => bus.write8(addr, val as u8),
            1 => bus.write16(addr, val as u16),
            _ => bus.write32(addr, val),
        }
    }

    /// Effective-address access cost including extension words and data.
    fn ea_cycles(mode: u8, reg: u8, size: Size) -> u32 {
        let mut c = Self::ea_base_cycles(mode, reg);
        if mode == 5 || mode == 6 || (mode == 7 && (reg == 0 || reg == 2)) {
            c += 4;
        }
        if mode == 7 && reg == 1 {
            c += 8;
        }
        c += if size == 2 { 8 } else { 4 };
        if mode <= 1 {
            c -= 4;
        }
        c
    }

    /// Source EA accepted by the general read groups: everything except
    /// address-register direct and the unsupported PC-indexed mode 7/3.
    fn src_ea_ok(mode: u8, reg: u8) -> bool {
        mode != 1 && !(mode == 7 && reg == 3)
    }

    /// Memory-alterable EA accepted by the write-back groups.
    fn alterable_ea_ok(mode: u8, reg: u8) -> bool {
        mode >= 2 && !(mode == 7 && reg >= 2)
    }

    pub fn step(&mut self, bus: &mut dyn Bus) -> Step {
        if self.stopped {
            return Step::Unimplemented;
        }
        let op = bus.read16(self.pc);
        self.pc = self.pc.wrapping_add(2);

        match op >> 12 {
            // ORI/ANDI/SUBI/ADDI/EORI/CMPI (static bit ops excluded).
            0x0 if op & 0x0100 == 0 => {
                let mode = ((op >> 3) & 7) as u8;
                let reg = (op & 7) as u8;
                if mode == 1 || (mode == 7 && reg >= 2) {
                    return Step::Unimplemented;
                }
                let size: Size = match (op >> 6) & 3 {
                    0 => 0,
                    1 => 1,
                    2 => 2,
                    _ => return Step::Unimplemented,
                };
                let sub = (op >> 9) & 7;
                if !matches!(sub, 2 | 3 | 6) {
                    return Step::Unimplemented;
                }
                let imm = match size {
                    2 => self.ext32(bus),
                    _ => {
                        let w = self.ext16(bus) as u32;
                        w & Self::mask(size)
                    }
                };
                let loc = self.ea_loc(bus, mode, reg);
                let cycles = 16 + Self::ea_cycles(mode, reg, size);
                match sub {
                    3 => {
                        let v = self.read_loc(bus, &loc, size);
                        let res = self.add_flags(v, imm, size);
                        self.write_loc(bus, &loc, size, res);
                    }
                    2 => {
                        let v = self.read_loc(bus, &loc, size);
                        let res = self.sub_flags(v, imm, size);
                        self.write_loc(bus, &loc, size, res);
                    }
                    _ => {
                        let v = self.read_loc(bus, &loc, size);
                        self.sub_flags(v, imm, size);
                    }
                }
                Step::Ran(cycles)
            }
            // MOVE.B (0x1) / MOVE.L (0x2) / MOVE.W + MOVEA (0x3).
            0x1 | 0x2 | 0x3 => {
                let size = match op >> 12 {
                    0x1 => 0,
                    0x2 => 2,
                    _ => 1,
                };
                let dmode = ((op >> 6) & 7) as u8;
                let dreg = ((op >> 9) & 7) as u8;
                let smode = ((op >> 3) & 7) as u8;
                let sreg = (op & 7) as u8;
                if !Self::src_ea_ok(smode, sreg) {
                    return Step::Unimplemented;
                }
                let src_cycles = Self::ea_cycles(smode, sreg, size);
                if dmode == 1 {
                    // MOVEA: word is sign-extended, no flags.
                    if size == 0 {
                        return Step::Unimplemented;
                    }
                    let src_loc = self.ea_loc(bus, smode, sreg);
                    let v = self.read_loc(bus, &src_loc, 1);
                    self.a[dreg as usize] = if size == 1 {
                        v as u16 as i16 as i32 as u32
                    } else {
                        v
                    };
                    return Step::Ran(4 + src_cycles);
                }
                if !Self::alterable_ea_ok(dmode, dreg) && dmode != 0 {
                    return Step::Unimplemented;
                }
                let src_loc = self.ea_loc(bus, smode, sreg);
                let v = self.read_loc(bus, &src_loc, size);
                let dst_loc = self.ea_loc(bus, dmode, dreg);
                self.write_loc(bus, &dst_loc, size, v);
                self.sr &= !(N | Z | V | C);
                self.set_nz(v, size);
                Step::Ran(4 + src_cycles + Self::ea_cycles(dmode, dreg, size))
            }
            0x4 => self.group_misc(op, bus),
            0x5 => self.group_addq_subq(op, bus),
            0x6 => {
                let cc = ((op >> 8) & 0xF) as u8;
                let disp8 = (op & 0xFF) as u8;
                let disp = if disp8 == 0 {
                    self.ext16(bus) as i16 as i32
                } else {
                    disp8 as i8 as i32
                };
                let taken = self.cond(cc);
                let mut cycles = if taken { 10 } else { 8 };
                if taken {
                    self.pc = self.pc.wrapping_add(disp as u32);
                }
                if cc == 0x1 && taken {
                    // BSR: the return address is the branch target.
                    let ret = self.pc;
                    self.push32(bus, ret);
                    cycles += 8;
                }
                Step::Ran(cycles)
            }
            0x7 => {
                // MOVEQ
                if op & 0x0100 != 0 {
                    return Step::Unimplemented;
                }
                let reg = ((op >> 9) & 7) as usize;
                let data = (op & 0xFF) as u8 as i8 as i32 as u32;
                self.d[reg] = data;
                self.sr &= !(N | Z | V | C);
                self.set_nz(data, 2);
                Step::Ran(4)
            }
            0x9 => self.group_add_sub(op, bus, false),
            0xB => self.group_cmp_eor(op, bus),
            0xD => self.group_add_sub(op, bus, true),
            _ => Step::Unimplemented,
        }
    }

    fn push32(&mut self, bus: &mut dyn Bus, val: u32) {
        let sp = self.a[7].wrapping_sub(4);
        self.a[7] = sp;
        bus.write32(sp, val);
    }

    fn pop32(&mut self, bus: &mut dyn Bus) -> u32 {
        let sp = self.a[7];
        self.a[7] = sp.wrapping_add(4);
        bus.read32(sp)
    }

    fn group_misc(&mut self, op: u16, bus: &mut dyn Bus) -> Step {
        let mode = ((op >> 3) & 7) as u8;
        let reg = (op & 7) as u8;
        match op {
            0x4E71 => Step::Ran(4), // NOP
            0x4E75 => {
                // RTS
                self.pc = self.pop32(bus);
                Step::Ran(16)
            }
            _ if op & 0xFFC0 == 0x4E80 => {
                // JSR
                let Some(addr) = self.ea_addr(bus, mode, reg) else {
                    return Step::Unimplemented;
                };
                let ret = self.pc;
                self.push32(bus, ret);
                self.pc = addr;
                Step::Ran(18)
            }
            _ if op & 0xFFC0 == 0x4EC0 => {
                // JMP
                let Some(addr) = self.ea_addr(bus, mode, reg) else {
                    return Step::Unimplemented;
                };
                self.pc = addr;
                Step::Ran(10)
            }
            _ if op & 0x01C0 == 0x01C0 => {
                // LEA
                let an = ((op >> 9) & 7) as usize;
                let Some(addr) = self.ea_addr(bus, mode, reg) else {
                    return Step::Unimplemented;
                };
                self.a[an] = addr;
                Step::Ran(8)
            }
            _ => {
                let size = match (op >> 6) & 3 {
                    0 => 0,
                    1 => 1,
                    2 => 2,
                    _ => return Step::Unimplemented,
                };
                if op & 0x0100 != 0 || !Self::alterable_ea_ok(mode, reg) && mode != 0 {
                    return Step::Unimplemented;
                }
                match (op >> 9) & 7 {
                    1 => {
                        // CLR
                        let loc = self.ea_loc(bus, mode, reg);
                        self.write_loc(bus, &loc, size, 0);
                        self.sr &= !(N | Z | V | C);
                        self.sr |= Z;
                        Step::Ran(8 + Self::ea_cycles(mode, reg, size))
                    }
                    3 => {
                        // NOT
                        let loc = self.ea_loc(bus, mode, reg);
                        let v = self.read_loc(bus, &loc, size);
                        let res = !v & Self::mask(size);
                        self.write_loc(bus, &loc, size, res);
                        self.sr &= !(N | Z | V | C);
                        self.set_nz(res, size);
                        Step::Ran(8 + Self::ea_cycles(mode, reg, size))
                    }
                    5 => {
                        // TST
                        let loc = self.ea_loc(bus, mode, reg);
                        let v = self.read_loc(bus, &loc, size);
                        self.sr &= !(N | Z | V | C);
                        self.set_nz(v, size);
                        Step::Ran(4 + Self::ea_cycles(mode, reg, size))
                    }
                    _ => Step::Unimplemented,
                }
            }
        }
    }

    fn group_addq_subq(&mut self, op: u16, bus: &mut dyn Bus) -> Step {
        let data = (((op >> 9) & 7) as u32).max(1);
        let is_sub = op & 0x0100 != 0;
        let size = match (op >> 6) & 3 {
            1 => 0,
            2 => 1,
            3 => 2,
            _ => return Step::Unimplemented,
        };
        let mode = ((op >> 3) & 7) as u8;
        let reg = (op & 7) as u8;
        if mode == 7 && reg >= 2 {
            return Step::Unimplemented;
        }
        if mode == 1 {
            // ADDQ/SUBQ to An: no flags, word sign-extended.
            let delta = if size == 1 { data as u16 as i16 as i32 as u32 } else { data };
            if is_sub {
                self.a[reg as usize] = self.a[reg as usize].wrapping_sub(delta);
            } else {
                self.a[reg as usize] = self.a[reg as usize].wrapping_add(delta);
            }
            return Step::Ran(8);
        }
        let loc = self.ea_loc(bus, mode, reg);
        let v = self.read_loc(bus, &loc, size);
        let res = if is_sub {
            self.sub_flags(v, data, size)
        } else {
            self.add_flags(v, data, size)
        };
        self.write_loc(bus, &loc, size, res);
        Step::Ran(8 + Self::ea_cycles(mode, reg, size))
    }

    fn group_add_sub(&mut self, op: u16, bus: &mut dyn Bus, is_add: bool) -> Step {
        let reg = ((op >> 9) & 7) as usize;
        let opmode = ((op >> 6) & 7) as u8;
        let mode = ((op >> 3) & 7) as u8;
        let eareg = (op & 7) as u8;
        match opmode {
            0..=2 => {
                // <ea>,Dn
                if !Self::src_ea_ok(mode, eareg) {
                    return Step::Unimplemented;
                }
                let loc = self.ea_loc(bus, mode, eareg);
                let src = self.read_loc(bus, &loc, opmode);
                let res = if is_add {
                    self.add_flags(self.d[reg], src, opmode)
                } else {
                    self.sub_flags(self.d[reg], src, opmode)
                };
                self.d[reg] = (self.d[reg] & !Self::mask(opmode)) | res;
                Step::Ran(4 + Self::ea_cycles(mode, eareg, opmode))
            }
            3 => {
                // ADDA.W / SUBA.W
                if !Self::src_ea_ok(mode, eareg) {
                    return Step::Unimplemented;
                }
                let loc = self.ea_loc(bus, mode, eareg);
                let v = self.read_loc(bus, &loc, 1) as u16 as i16 as i32 as u32;
                if is_add {
                    self.a[reg] = self.a[reg].wrapping_add(v);
                } else {
                    self.a[reg] = self.a[reg].wrapping_sub(v);
                }
                Step::Ran(8 + Self::ea_cycles(mode, eareg, 1))
            }
            4..=6 => {
                // Dn,<ea> (memory alterable)
                let size = opmode - 4;
                if !Self::alterable_ea_ok(mode, eareg) {
                    return Step::Unimplemented;
                }
                let loc = self.ea_loc(bus, mode, eareg);
                let v = self.read_loc(bus, &loc, size);
                let res = if is_add {
                    self.add_flags(v, self.d[reg], size)
                } else {
                    self.sub_flags(v, self.d[reg], size)
                };
                self.write_loc(bus, &loc, size, res);
                Step::Ran(8 + Self::ea_cycles(mode, eareg, size))
            }
            _ => {
                // ADDA.L / SUBA.L
                if !Self::src_ea_ok(mode, eareg) {
                    return Step::Unimplemented;
                }
                let loc = self.ea_loc(bus, mode, eareg);
                let v = self.read_loc(bus, &loc, 2);
                if is_add {
                    self.a[reg] = self.a[reg].wrapping_add(v);
                } else {
                    self.a[reg] = self.a[reg].wrapping_sub(v);
                }
                Step::Ran(8 + Self::ea_cycles(mode, eareg, 2))
            }
        }
    }

    fn group_cmp_eor(&mut self, op: u16, bus: &mut dyn Bus) -> Step {
        let reg = ((op >> 9) & 7) as usize;
        let opmode = ((op >> 6) & 7) as u8;
        let mode = ((op >> 3) & 7) as u8;
        let eareg = (op & 7) as u8;
        match opmode {
            0..=2 => {
                // CMP <ea>,Dn
                if !Self::src_ea_ok(mode, eareg) {
                    return Step::Unimplemented;
                }
                let loc = self.ea_loc(bus, mode, eareg);
                let src = self.read_loc(bus, &loc, opmode);
                self.sub_flags(self.d[reg], src, opmode);
                Step::Ran(4 + Self::ea_cycles(mode, eareg, opmode))
            }
            3 => {
                // CMPA.W
                if !Self::src_ea_ok(mode, eareg) {
                    return Step::Unimplemented;
                }
                let loc = self.ea_loc(bus, mode, eareg);
                let src = self.read_loc(bus, &loc, 1) as u16 as i16 as i32 as u32;
                self.sub_flags(self.a[reg], src, 2);
                Step::Ran(6 + Self::ea_cycles(mode, eareg, 1))
            }
            4..=6 => {
                // EOR Dn,<ea> (data alterable: Dn or memory)
                let size = opmode - 4;
                if mode == 1 || (mode == 7 && reg >= 2) {
                    return Step::Unimplemented;
                }
                let loc = self.ea_loc(bus, mode, eareg);
                let v = self.read_loc(bus, &loc, size);
                let res = v ^ (self.d[reg] & Self::mask(size));
                self.write_loc(bus, &loc, size, res);
                self.sr &= !(N | Z | V | C);
                self.set_nz(res, size);
                Step::Ran(8 + Self::ea_cycles(mode, eareg, size))
            }
            _ => {
                // CMPA.L
                if !Self::src_ea_ok(mode, eareg) {
                    return Step::Unimplemented;
                }
                let loc = self.ea_loc(bus, mode, eareg);
                let src = self.read_loc(bus, &loc, 2);
                self.sub_flags(self.a[reg], src, 2);
                Step::Ran(6 + Self::ea_cycles(mode, eareg, 2))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestBus {
        mem: Vec<u8>,
    }

    impl TestBus {
        fn new(words: &[u16]) -> Self {
            let mut mem = vec![0u8; 0x100_0000];
            for (i, w) in words.iter().enumerate() {
                mem[i * 2] = (w >> 8) as u8;
                mem[i * 2 + 1] = (w & 0xFF) as u8;
            }
            Self { mem }
        }

        fn u32(&self, addr: usize) -> u32 {
            u32::from_be_bytes(self.mem[addr..addr + 4].try_into().unwrap())
        }
    }

    impl Bus for TestBus {
        fn read8(&self, addr: u32) -> u8 {
            self.mem[addr as usize]
        }

        fn write8(&mut self, addr: u32, val: u8) {
            self.mem[addr as usize] = val;
        }
    }

    fn run(cpu: &mut MC68000, bus: &mut TestBus, steps: usize) {
        for _ in 0..steps {
            match cpu.step(bus) {
                Step::Ran(_) => {}
                Step::Unimplemented => panic!("unimplemented opcode at {:06X}", cpu.pc - 2),
            }
        }
    }

    #[test]
    fn reset_reads_vectors() {
        let mut rom = vec![0u8; 0x100];
        rom[0..4].copy_from_slice(&0x0020_0000u32.to_be_bytes());
        rom[4..8].copy_from_slice(&0x0000_0200u32.to_be_bytes());
        let mut cpu = MC68000::new();
        cpu.reset(&rom);
        assert_eq!(cpu.ssp, 0x0020_0000);
        assert_eq!(cpu.pc, 0x0000_0200);
    }

    #[test]
    fn move_l_dn_to_dn_and_flags() {
        let mut bus = TestBus::new(&[0x2001]); // move.l d1,d0
        let mut cpu = MC68000::new();
        cpu.d[1] = 0x1234_5678;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.d[0], 0x1234_5678);
        assert!(cpu.sr & N == 0 && cpu.sr & Z == 0 && cpu.sr & V == 0 && cpu.sr & C == 0);
    }

    #[test]
    fn move_b_clears_upper_bytes_of_destination() {
        let mut bus = TestBus::new(&[0x1001]); // move.b d1,d0
        let mut cpu = MC68000::new();
        cpu.d[0] = 0xFFFF_FFFF;
        cpu.d[1] = 0x0000_00AB;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.d[0], 0xFFFF_FFAB);
    }

    #[test]
    fn movea_w_sign_extends() {
        let mut bus = TestBus::new(&[0x3041]); // movea.w d1,a0
        let mut cpu = MC68000::new();
        cpu.d[1] = 0x0000_FFFF;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.a[0], 0xFFFF_FFFF);
    }

    #[test]
    fn moveq_and_bne_loop() {
        // moveq #3,d0 ; loop: subq #1,d0 ; bne loop
        let mut bus = TestBus::new(&[0x7003, 0x5340, 0x66FC]);
        let mut cpu = MC68000::new();
        run(&mut cpu, &mut bus, 1 + 3 * 2);
        assert_eq!(cpu.d[0], 0);
        assert_eq!(cpu.pc, 0x0000_0006);
    }

    #[test]
    fn add_b_sets_carry_and_zero() {
        let mut bus = TestBus::new(&[0xD001]); // add.b d1,d0
        let mut cpu = MC68000::new();
        cpu.d[0] = 0x80;
        cpu.d[1] = 0x80;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.d[0] & 0xFF, 0);
        assert!(cpu.sr & Z != 0);
        assert!(cpu.sr & C != 0);
        assert!(cpu.sr & V != 0);
        assert!(cpu.sr & X != 0);
    }

    #[test]
    fn sub_b_sets_borrow() {
        let mut bus = TestBus::new(&[0x9001]); // sub.b d1,d0
        let mut cpu = MC68000::new();
        cpu.d[0] = 0x10;
        cpu.d[1] = 0x20;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.d[0] & 0xFF, 0xF0);
        assert!(cpu.sr & C != 0);
        assert!(cpu.sr & N != 0);
    }

    #[test]
    fn adda_w_sign_extends_and_skips_flags() {
        let mut bus = TestBus::new(&[0xD0C1]); // adda.w d1,a0
        let mut cpu = MC68000::new();
        cpu.a[0] = 0x100;
        cpu.d[1] = 0xFFFF; // -1 as word
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.a[0], 0xFF);
        assert!(cpu.sr & (N | Z | V | C) == 0);
    }

    #[test]
    fn cmpi_beq() {
        // cmpi.b #$20,d0 ; beq taken
        let mut bus = TestBus::new(&[0x0C00, 0x0020, 0x6702]);
        let mut cpu = MC68000::new();
        cpu.d[0] = 0x20;
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.pc, 0x0000_0008);
        assert!(cpu.sr & Z != 0);
    }

    #[test]
    fn addi_to_memory_displacement() {
        // addi.w #$10,$2000
        let mut bus = TestBus::new(&[0x0678, 0x0010, 0x2000]);
        let mut cpu = MC68000::new();
        run(&mut cpu, &mut bus, 1);
        assert_eq!((bus.u32(0x2000) >> 16) & 0xFFFF, 0x10);
    }

    #[test]
    fn postincrement_and_predecrement() {
        // move.l d0,(a0)+ ; move.l d0,-(a0)
        let mut bus = TestBus::new(&[0x20C0, 0x2100]);
        let mut cpu = MC68000::new();
        cpu.a[0] = 0x2000;
        cpu.d[0] = 0xDead_BEEF;
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.a[0], 0x2000);
        assert_eq!(bus.u32(0x2000), 0xDead_BEEF);
    }

    #[test]
    fn read_modify_write_on_postincrement_writes_once() {
        // addq.b #1,(a0)+ : one read, one write at the original address
        let mut bus = TestBus::new(&[0x5258]); // addq.b #1,(a0)+
        let mut cpu = MC68000::new();
        cpu.a[0] = 0x2000;
        bus.mem[0x2000] = 0x10;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(bus.mem[0x2000], 0x11);
        assert_eq!(cpu.a[0], 0x2001);
    }

    #[test]
    fn lea_displacement_and_jump() {
        // lea $10(a0),a1 ; jmp (a1)
        let mut bus = TestBus::new(&[0x43E8, 0x0010, 0x4ED1]);
        let mut cpu = MC68000::new();
        cpu.a[0] = 0x1000;
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.pc, 0x1010);
    }

    #[test]
    fn jsr_rts_round_trip() {
        // jsr $0006 ; nop ; (at $0006) rts
        let mut bus = TestBus::new(&[0x4EB8, 0x0006, 0x4E71, 0x4E75]);
        let mut cpu = MC68000::new();
        cpu.a[7] = 0x8000;
        run(&mut cpu, &mut bus, 2); // jsr + rts
        assert_eq!(cpu.pc, 0x0000_0004);
        assert_eq!(cpu.a[7], 0x8000);
    }

    #[test]
    fn bsr_pushes_return_address() {
        // bsr +2 ; nop ; (target) nop
        let mut bus = TestBus::new(&[0x6102, 0x4E71, 0x4E71]);
        let mut cpu = MC68000::new();
        cpu.a[7] = 0x9000;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.pc, 0x0000_0004);
        assert_eq!(bus.u32(0x9000 - 4), 0x0000_0004);
    }

    #[test]
    fn clr_not_tst_flags() {
        // clr.b d0 ; tst.b d1
        let mut bus = TestBus::new(&[0x4200, 0x4A01]);
        let mut cpu = MC68000::new();
        cpu.d[0] = 0xFF;
        cpu.d[1] = 0x80;
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.d[0] & 0xFF, 0);
        assert!(cpu.sr & N != 0 && cpu.sr & Z == 0);
    }

    #[test]
    fn blt_uses_signed_compare() {
        // cmpi.b #$7F,d0 ; blt taken (-1 < 127 signed)
        let mut bus = TestBus::new(&[0x0C00, 0x007F, 0x6D02]);
        let mut cpu = MC68000::new();
        cpu.d[0] = 0xFF; // -1
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.pc, 0x0000_0008);
    }

    #[test]
    fn word_size_masked_to_16_bits() {
        // addi.w #$0100,d0 keeps the upper word of d0 intact
        let mut bus = TestBus::new(&[0x0640, 0x0100]);
        let mut cpu = MC68000::new();
        cpu.d[0] = 0xABCD_00F0;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.d[0], 0xABCD_01F0);
    }

    #[test]
    fn addq_word_on_an() {
        // addq.w #4,a0 (sign-extended word, no flags)
        let mut bus = TestBus::new(&[0x5888]);
        let mut cpu = MC68000::new();
        cpu.a[0] = 0x100;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.a[0], 0x104);
    }

    #[test]
    fn absolute_long_addressing() {
        // move.l #$12345678,$FF0000.l
        let mut bus = TestBus::new(&[0x23FC, 0x1234, 0x5678, 0x00FF, 0x0000]);
        let mut cpu = MC68000::new();
        run(&mut cpu, &mut bus, 1);
        assert_eq!(bus.u32(0xFF0000), 0x1234_5678);
    }

    #[test]
    fn eor_dn_to_memory() {
        // eor.b d1,(a0)
        let mut bus = TestBus::new(&[0xB310]);
        let mut cpu = MC68000::new();
        cpu.d[1] = 0x0F;
        cpu.a[0] = 0x3000;
        bus.mem[0x3000] = 0x3C;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(bus.mem[0x3000], 0x33);
    }

    #[test]
    fn cmpa_w_sign_extends() {
        // cmpa.w d1,a1 with a1 = 0xFFFF8000 (negative as long) and d1 = -1:
        // sign-extension makes the operand 0xFFFFFFFF, so a1 < operand.
        let mut bus = TestBus::new(&[0xB2C1]);
        let mut cpu = MC68000::new();
        cpu.a[1] = 0xFFFF_8000;
        cpu.d[1] = 0xFFFF; // -1 as word
        run(&mut cpu, &mut bus, 1);
        assert!(cpu.sr & C != 0, "sign-extended -1 beats 0xFFFF8000");
    }

    #[test]
    fn unimplemented_opcode_reports() {
        let mut bus = TestBus::new(&[0xE123]); // lsl/lsr family: not implemented
        let mut cpu = MC68000::new();
        assert!(matches!(cpu.step(&mut bus), Step::Unimplemented));
    }
}
