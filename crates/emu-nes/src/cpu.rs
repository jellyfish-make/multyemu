//! MOS 6502 CPU (the NES 2A03's core, decimal mode disabled).
//!
//! Implements every official opcode with correct cycle counts, including
//! page-cross penalties and branch penalties.

/// Memory the CPU can see: RAM, PPU/APU/IO registers and the cartridge.
pub trait Bus {
    fn read(&mut self, addr: u16) -> u8;
    fn write(&mut self, addr: u16, val: u8);
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cpu {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub pc: u16,
    pub n: bool,
    pub v: bool,
    pub d: bool,
    pub i: bool,
    pub z: bool,
    pub c: bool,
}

/// Addressing modes of the official instruction set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Implied,
    Accumulator,
    Immediate,
    ZeroPage,
    ZeroPageX,
    ZeroPageY,
    Absolute,
    AbsoluteX,
    AbsoluteY,
    IndirectX,
    IndirectY,
    Relative,
}

#[rustfmt::skip]
fn mode_of(op: u8) -> Mode {
    use Mode::*;
    match op {
        0xA9|0xA2|0xA0|0x29|0x09|0x49|0x69|0xE9|0xC9|0xE0|0xC0 => Immediate,

        0xA5|0xA6|0xA4|0x85|0x86|0x84|0x25|0x05|0x45|0x24|0x65|0xE5|0xC5
        |0xE4|0xC4|0xE6|0xC6|0x06|0x46|0x26|0x66 => ZeroPage,

        0xB5|0x95|0x35|0x15|0x75|0xD5|0xF5|0xF6|0xD6|0x16|0x56|0x36|0x76
        |0xB4|0x94 => ZeroPageX,
        0xB6|0x96 => ZeroPageY,

        0xAD|0xAE|0xAC|0x8D|0x8E|0x8C|0x2D|0x0D|0x4D|0x2C|0x6D|0xED|0xCD
        |0xEC|0xCC|0xEE|0xCE|0x0E|0x4E|0x2E|0x6E|0x4C|0x6C|0x20 => Absolute,

        0xBD|0x9D|0x3D|0x1D|0x5D|0x7D|0xDD|0xFD|0xBC|0xFE|0xDE
        |0x1E|0x3E|0x5E|0x7E => AbsoluteX,
        0xB9|0x99|0x39|0x19|0x59|0x79|0xF9|0xD9|0xBE => AbsoluteY,

        0xA1|0x81|0x21|0x01|0x61|0xE1|0xC1 => IndirectX,
        0xB1|0x91|0x31|0x11|0x71|0xF1|0xD1 => IndirectY,

        0x10|0x30|0x50|0x70|0x90|0xB0|0xD0|0xF0 => Relative,

        0x0A|0x4A|0x2A|0x6A => Accumulator,

        _ => Implied,
    }
}

/// Base cycles per opcode; page-cross and branch penalties add on top.
#[rustfmt::skip]
const BASE_CYCLES: [u8; 256] = [
    7,6,2,2,2,3,5,2,3,2,2,2,2,4,6,2,  2,5,2,2,2,4,6,2,2,4,2,2,2,4,7,2,
    6,6,2,2,3,3,5,2,4,2,2,2,4,4,6,2,  2,5,2,2,4,4,6,2,2,4,2,2,2,4,7,2,
    6,6,2,2,3,3,5,2,3,2,2,2,3,4,6,2,  2,5,2,2,4,4,6,2,2,4,2,2,2,4,7,2,
    6,6,2,2,3,3,5,2,4,2,2,2,5,4,6,2,  2,5,2,2,4,4,6,2,2,4,2,2,2,4,7,2,
    2,6,2,2,3,3,3,2,2,2,2,2,4,4,4,2,  2,6,2,2,4,4,4,2,2,5,2,2,2,5,0,2,
    2,6,2,2,3,3,3,2,2,2,2,2,4,4,4,2,  2,5,2,2,4,4,4,2,2,4,2,2,4,4,4,2,
    2,6,2,2,3,3,5,2,2,2,2,2,4,4,6,2,  2,5,2,2,4,4,6,2,2,4,2,2,2,4,7,2,
    2,6,2,2,3,3,5,2,2,2,2,2,4,4,6,2,  2,5,2,2,4,4,6,2,2,4,2,2,2,4,7,2,
];

impl Cpu {
    pub fn new() -> Self {
        Self {
            sp: 0xFD,
            i: true,
            ..Default::default()
        }
    }

    pub fn reset(&mut self, bus: &mut dyn Bus) {
        self.sp = 0xFD;
        self.i = true;
        let lo = bus.read(0xFFFC) as u16;
        let hi = bus.read(0xFFFD) as u16;
        self.pc = (hi << 8) | lo;
    }

    pub fn as_status(&self) -> u8 {
        let mut p = 0u8;
        if self.n { p |= 0x80; }
        if self.v { p |= 0x40; }
        p |= 0x20;
        if self.d { p |= 0x08; }
        if self.i { p |= 0x04; }
        if self.z { p |= 0x02; }
        if self.c { p |= 0x01; }
        p
    }

    pub fn from_status(&mut self, p: u8) {
        self.n = p & 0x80 != 0;
        self.v = p & 0x40 != 0;
        self.d = p & 0x08 != 0;
        self.i = p & 0x04 != 0;
        self.z = p & 0x02 != 0;
        self.c = p & 0x01 != 0;
    }

    fn push(&mut self, bus: &mut dyn Bus, val: u8) {
        bus.write(0x0100 | self.sp as u16, val);
        self.sp = self.sp.wrapping_sub(1);
    }

    fn pop(&mut self, bus: &mut dyn Bus) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        bus.read(0x0100 | self.sp as u16)
    }

    fn push16(&mut self, bus: &mut dyn Bus, val: u16) {
        self.push(bus, (val >> 8) as u8);
        self.push(bus, val as u8);
    }

    fn pop16(&mut self, bus: &mut dyn Bus) -> u16 {
        let lo = self.pop(bus) as u16;
        let hi = self.pop(bus) as u16;
        (hi << 8) | lo
    }

    fn fetch(&mut self, bus: &mut dyn Bus) -> u8 {
        let v = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    fn fetch16(&mut self, bus: &mut dyn Bus) -> u16 {
        let lo = self.fetch(bus) as u16;
        let hi = self.fetch(bus) as u16;
        (hi << 8) | lo
    }

    fn set_nz(&mut self, val: u8) {
        self.n = val & 0x80 != 0;
        self.z = val == 0;
    }

    fn adc(&mut self, m: u8) {
        let sum = self.a as u16 + m as u16 + self.c as u16;
        self.c = sum > 0xFF;
        self.v = ((self.a ^ m) & 0x80) == 0 && ((self.a ^ sum as u8) & 0x80) != 0;
        self.a = sum as u8;
        self.set_nz(self.a);
    }

    fn sbc(&mut self, m: u8) {
        self.adc(!m);
    }

    fn compare(&mut self, reg: u8, m: u8) {
        let diff = reg.wrapping_sub(m);
        self.c = reg >= m;
        self.set_nz(diff);
    }

    fn asl(&mut self, v: u8) -> u8 {
        self.c = v & 0x80 != 0;
        v << 1
    }
    fn lsr(&mut self, v: u8) -> u8 {
        self.c = v & 0x01 != 0;
        v >> 1
    }
    fn rol(&mut self, v: u8) -> u8 {
        let carry_in = self.c as u8;
        self.c = v & 0x80 != 0;
        (v << 1) | carry_in
    }
    fn ror(&mut self, v: u8) -> u8 {
        let carry_in = (self.c as u8) << 7;
        self.c = v & 0x01 != 0;
        (v >> 1) | carry_in
    }

    /// Service a non-maskable interrupt (vector $FFFA).
    pub fn nmi(&mut self, bus: &mut dyn Bus) {
        self.push16(bus, self.pc);
        self.push(bus, self.as_status() & !0x10);
        self.i = true;
        let lo = bus.read(0xFFFA) as u16;
        let hi = bus.read(0xFFFB) as u16;
        self.pc = (hi << 8) | lo;
    }

    /// Operand value for an instruction: immediate byte or memory read.
    fn operand(&self, bus: &mut dyn Bus, imm: Option<u8>, addr: Option<u16>) -> u8 {
        match imm {
            Some(v) => v,
            None => bus.read(addr.unwrap_or(0)),
        }
    }

    /// Execute one instruction; returns the cycles it took.
    pub fn step(&mut self, bus: &mut dyn Bus) -> u8 {
        let op = self.fetch(bus);
        let mode = mode_of(op);
        let mut cycles = BASE_CYCLES[op as usize];
        let mut page_crossed = false;
        let mut imm: Option<u8> = None;

        let addr = match mode {
            Mode::Implied | Mode::Accumulator | Mode::Relative => None,
            Mode::Immediate => {
                let v = self.fetch(bus);
                imm = Some(v);
                None
            }
            Mode::ZeroPage => Some(self.fetch(bus) as u16),
            Mode::ZeroPageX => Some(self.fetch(bus).wrapping_add(self.x) as u16),
            Mode::ZeroPageY => Some(self.fetch(bus).wrapping_add(self.y) as u16),
            Mode::Absolute => Some(self.fetch16(bus)),
            Mode::AbsoluteX => {
                let base = self.fetch16(bus);
                let a = base.wrapping_add(self.x as u16);
                page_crossed = (base & 0xFF00) != (a & 0xFF00);
                Some(a)
            }
            Mode::AbsoluteY => {
                let base = self.fetch16(bus);
                let a = base.wrapping_add(self.y as u16);
                page_crossed = (base & 0xFF00) != (a & 0xFF00);
                Some(a)
            }
            Mode::IndirectX => {
                let ptr = self.fetch(bus).wrapping_add(self.x);
                let lo = bus.read(ptr as u16) as u16;
                let hi = bus.read(ptr.wrapping_add(1) as u16) as u16;
                Some((hi << 8) | lo)
            }
            Mode::IndirectY => {
                let ptr = self.fetch(bus);
                let lo = bus.read(ptr as u16) as u16;
                let hi = bus.read(ptr.wrapping_add(1) as u16) as u16;
                let base = (hi << 8) | lo;
                let a = base.wrapping_add(self.y as u16);
                page_crossed = (base & 0xFF00) != (a & 0xFF00);
                Some(a)
            }
        };

        match op {
            // ---- Loads ----
            0xA9 | 0xA5 | 0xB5 | 0xAD | 0xBD | 0xB9 | 0xA1 | 0xB1 => {
                self.a = self.operand(bus, imm, addr);
                self.set_nz(self.a);
                if page_crossed { cycles += 1; }
            }
            0xA2 | 0xA6 | 0xB6 | 0xAE | 0xBE => {
                self.x = self.operand(bus, imm, addr);
                self.set_nz(self.x);
                if page_crossed { cycles += 1; }
            }
            0xA0 | 0xA4 | 0xB4 | 0xAC | 0xBC => {
                self.y = self.operand(bus, imm, addr);
                self.set_nz(self.y);
                if page_crossed { cycles += 1; }
            }

            // ---- Stores ----
            0x85 | 0x95 | 0x8D | 0x9D | 0x99 | 0x81 | 0x91 => bus.write(addr.unwrap_or(0), self.a),
            0x86 | 0x96 | 0x8E => bus.write(addr.unwrap_or(0), self.x),
            0x84 | 0x94 | 0x8C => bus.write(addr.unwrap_or(0), self.y),

            // ---- Logic ----
            0x29 | 0x25 | 0x35 | 0x2D | 0x3D | 0x39 | 0x21 | 0x31 => {
                self.a &= self.operand(bus, imm, addr);
                self.set_nz(self.a);
                if page_crossed { cycles += 1; }
            }
            0x09 | 0x05 | 0x15 | 0x0D | 0x1D | 0x19 | 0x01 | 0x11 => {
                self.a |= self.operand(bus, imm, addr);
                self.set_nz(self.a);
                if page_crossed { cycles += 1; }
            }
            0x49 | 0x45 | 0x55 | 0x4D | 0x5D | 0x59 | 0x41 | 0x51 => {
                self.a ^= self.operand(bus, imm, addr);
                self.set_nz(self.a);
                if page_crossed { cycles += 1; }
            }
            0x24 | 0x2C => {
                let m = self.operand(bus, imm, addr);
                self.set_nz(self.a & m);
                self.v = m & 0x40 != 0;
            }

            // ---- Arithmetic ----
            0x69 | 0x65 | 0x75 | 0x6D | 0x7D | 0x79 | 0x61 | 0x71 => {
                let m = self.operand(bus, imm, addr);
                self.adc(m);
                if page_crossed { cycles += 1; }
            }
            0xE9 | 0xE5 | 0xF5 | 0xED | 0xFD | 0xF9 | 0xE1 | 0xF1 => {
                let m = self.operand(bus, imm, addr);
                self.sbc(m);
                if page_crossed { cycles += 1; }
            }
            0xC9 | 0xC5 | 0xD5 | 0xCD | 0xDD | 0xD9 | 0xC1 | 0xD1 => {
                self.compare(self.a, self.operand(bus, imm, addr));
                if page_crossed { cycles += 1; }
            }
            0xE0 | 0xE4 | 0xEC => self.compare(self.x, self.operand(bus, imm, addr)),
            0xC0 | 0xC4 | 0xCC => self.compare(self.y, self.operand(bus, imm, addr)),

            // ---- Inc / dec (memory) ----
            0xE6 | 0xF6 | 0xEE | 0xFE => {
                let a = addr.unwrap_or(0);
                let m = bus.read(a).wrapping_add(1);
                bus.write(a, m);
                self.set_nz(m);
            }
            0xC6 | 0xD6 | 0xCE | 0xDE => {
                let a = addr.unwrap_or(0);
                let m = bus.read(a).wrapping_sub(1);
                bus.write(a, m);
                self.set_nz(m);
            }

            // ---- Inc / dec (registers) ----
            0xE8 => { self.x = self.x.wrapping_add(1); self.set_nz(self.x); }
            0xC8 => { self.y = self.y.wrapping_add(1); self.set_nz(self.y); }
            0xCA => { self.x = self.x.wrapping_sub(1); self.set_nz(self.x); }
            0x88 => { self.y = self.y.wrapping_sub(1); self.set_nz(self.y); }

            // ---- Shifts ----
            0x0A => { self.a = self.asl(self.a); self.set_nz(self.a); }
            0x06 | 0x16 | 0x0E | 0x1E => {
                let a = addr.unwrap_or(0);
                let m = self.asl(bus.read(a));
                bus.write(a, m);
                self.set_nz(m);
            }
            0x4A => { self.a = self.lsr(self.a); self.set_nz(self.a); }
            0x46 | 0x56 | 0x4E | 0x5E => {
                let a = addr.unwrap_or(0);
                let m = self.lsr(bus.read(a));
                bus.write(a, m);
                self.set_nz(m);
            }
            0x2A => { self.a = self.rol(self.a); self.set_nz(self.a); }
            0x26 | 0x36 | 0x2E | 0x3E => {
                let a = addr.unwrap_or(0);
                let m = self.rol(bus.read(a));
                bus.write(a, m);
                self.set_nz(m);
            }
            0x6A => { self.a = self.ror(self.a); self.set_nz(self.a); }
            0x66 | 0x76 | 0x6E | 0x7E => {
                let a = addr.unwrap_or(0);
                let m = self.ror(bus.read(a));
                bus.write(a, m);
                self.set_nz(m);
            }

            // ---- Jumps / subroutines / interrupts ----
            0x4C => self.pc = addr.unwrap_or(0),
            0x6C => {
                let ptr = addr.unwrap_or(0);
                let lo = bus.read(ptr) as u16;
                let hi = bus.read((ptr & 0xFF00) | ptr.wrapping_add(1) & 0x00FF) as u16;
                self.pc = (hi << 8) | lo;
            }
            0x20 => {
                let target = addr.unwrap_or(0);
                let ret = self.pc.wrapping_sub(1);
                self.push16(bus, ret);
                self.pc = target;
            }
            0x60 => self.pc = self.pop16(bus).wrapping_add(1),
            0x40 => {
                let p = self.pop(bus);
                self.from_status(p);
                self.pc = self.pop16(bus);
            }
            0x00 => {
                let ret = self.pc.wrapping_add(1);
                self.push16(bus, ret);
                self.push(bus, self.as_status() | 0x10);
                self.i = true;
                let lo = bus.read(0xFFFE) as u16;
                let hi = bus.read(0xFFFF) as u16;
                self.pc = (hi << 8) | lo;
            }

            // ---- Branches ----
            0x10 | 0x30 | 0x50 | 0x70 | 0x90 | 0xB0 | 0xD0 | 0xF0 => {
                let taken = match op {
                    0x10 => !self.n, 0x30 => self.n,
                    0x50 => !self.v, 0x70 => self.v,
                    0x90 => !self.c, 0xB0 => self.c,
                    0xD0 => !self.z, 0xF0 => self.z,
                    _ => false,
                };
                let offset = self.fetch(bus) as i8 as i16;
                if taken {
                    let old = self.pc;
                    self.pc = (self.pc as i16).wrapping_add(offset) as u16;
                    cycles += 1;
                    if (old & 0xFF00) != (self.pc & 0xFF00) {
                        cycles += 1;
                    }
                }
            }

            // ---- Transfers ----
            0xAA => { self.x = self.a; self.set_nz(self.x); }
            0xA8 => { self.y = self.a; self.set_nz(self.y); }
            0x8A => { self.a = self.x; self.set_nz(self.a); }
            0x98 => { self.a = self.y; self.set_nz(self.a); }
            0xBA => { self.x = self.sp; self.set_nz(self.x); }
            0x9A => { self.sp = self.x; }

            // ---- Stack ----
            0x48 => self.push(bus, self.a),
            0x08 => self.push(bus, self.as_status() | 0x30),
            0x68 => { self.a = self.pop(bus); self.set_nz(self.a); }
            0x28 => {
                let p = self.pop(bus);
                self.from_status(p);
            }

            // ---- Flags ----
            0x18 => self.c = false,
            0x38 => self.c = true,
            0x58 => self.i = false,
            0x78 => self.i = true,
            0xB8 => self.v = false,
            0xD8 => self.d = false,
            0xF8 => self.d = true,

            0xEA => {} // NOP
            _ => {}    // unofficial opcodes treated as NOP for now
        }

        cycles
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ram(Vec<u8>);

    impl Ram {
        fn new() -> Self {
            let mut r = vec![0u8; 0x10000];
            r[0xFFFC] = 0x00;
            r[0xFFFD] = 0x80;
            Self(r)
        }
    }

    impl Bus for Ram {
        fn read(&mut self, addr: u16) -> u8 { self.0[addr as usize] }
        fn write(&mut self, addr: u16, val: u8) { self.0[addr as usize] = val; }
    }

    fn cpu_with(program: &[u8]) -> (Cpu, Ram) {
        let mut ram = Ram::new();
        ram.0[0x8000..0x8000 + program.len()].copy_from_slice(program);
        let mut cpu = Cpu::new();
        cpu.reset(&mut ram);
        (cpu, ram)
    }

    fn run(program: &[u8], steps: usize) -> (Cpu, Ram) {
        let (mut cpu, mut ram) = cpu_with(program);
        for _ in 0..steps {
            cpu.step(&mut ram);
        }
        (cpu, ram)
    }

    #[test]
    fn lda_immediate_sets_flags() {
        let (cpu, _) = run(&[0xA9, 0x42, 0x00], 1);
        assert_eq!(cpu.a, 0x42);
        assert!(!cpu.z && !cpu.n);

        let (cpu, _) = run(&[0xA9, 0x00, 0x00], 1);
        assert!(cpu.z);

        let (cpu, _) = run(&[0xA9, 0x80, 0x00], 1);
        assert!(cpu.n);
    }

    #[test]
    fn adc_carries_and_overflows() {
        // CLC; LDA #$FF; ADC #$01 -> A=0, C=1, Z=1
        let (cpu, _) = run(&[0x18, 0xA9, 0xFF, 0x69, 0x01, 0x00], 3);
        assert_eq!(cpu.a, 0x00);
        assert!(cpu.c && cpu.z);

        // LDA #$50; ADC #$50 -> V set (positive + positive = negative)
        let (cpu, _) = run(&[0xA9, 0x50, 0x69, 0x50, 0x00], 2);
        assert_eq!(cpu.a, 0xA0);
        assert!(cpu.v && cpu.n && !cpu.c);
    }

    #[test]
    fn sbc_borrows() {
        // SEC; LDA #$05; SBC #$0A -> A=0xFB, C=0 (borrow), N=1
        let (cpu, _) = run(&[0x38, 0xA9, 0x05, 0xE9, 0x0A, 0x00], 3);
        assert_eq!(cpu.a, 0xFB);
        assert!(!cpu.c && cpu.n);
    }

    #[test]
    fn branch_taken_and_not_taken() {
        // LDA #$01; BNE +2 (skips LDA #$07); STA $02 stores A=$01
        let (cpu, ram) = run(&[0xA9, 0x01, 0xD0, 0x02, 0xA9, 0x07, 0x85, 0x02, 0x00], 3);
        assert_eq!(cpu.pc, 0x8008);
        assert_eq!(ram.0[0x02], 0x01);

        // LDA #$00; BEQ +2; LDA #$07; STA $03
        let (cpu, ram) = run(&[0xA9, 0x00, 0xF0, 0x02, 0xA9, 0x07, 0x85, 0x03, 0x00], 3);
        assert_eq!(cpu.pc, 0x8008);
        assert_eq!(ram.0[0x03], 0x00);
    }

    #[test]
    fn jsr_rts_roundtrip() {
        // JSR $8005; at $8005: RTS
        let (cpu, _) = run(&[0x20, 0x05, 0x80, 0xEA, 0xEA, 0x60, 0x00], 2);
        assert_eq!(cpu.pc, 0x8003);
    }

    #[test]
    fn asl_sets_carry() {
        let (cpu, _) = run(&[0xA9, 0x80, 0x0A, 0x00], 2);
        assert_eq!(cpu.a, 0x00);
        assert!(cpu.c && cpu.z);
    }

    #[test]
    fn zero_page_x_addressing() {
        let (mut cpu, mut ram) = cpu_with(&[0xA2, 0x05, 0xB5, 0x10, 0x00]);
        ram.0[0x15] = 0x77;
        for _ in 0..2 { cpu.step(&mut ram); }
        assert_eq!(cpu.a, 0x77);
    }

    #[test]
    fn absolute_x_page_cross_penalty() {
        // LDA $80FF,X with X=1 crosses the page: 4+1 = 5 cycles
        let (mut cpu, mut ram) = cpu_with(&[0xA2, 0x01, 0xBD, 0xFF, 0x80, 0x00]);
        ram.0[0x8100] = 0x42;
        let mut total = 0;
        for _ in 0..2 { total += cpu.step(&mut ram) as u32; }
        assert_eq!(cpu.a, 0x42);
        assert_eq!(total, 2 + 5);
    }

    #[test]
    fn indirect_y_wraps_zero_page() {
        // LDA ($FF),Y with ($FF)=0x80, ($00)=0x02, Y=1 -> reads $0281
        let (mut cpu, mut ram) = cpu_with(&[0xA0, 0x01, 0xB1, 0xFF, 0x00]);
        ram.0[0xFF] = 0x80;
        ram.0[0x00] = 0x02;
        ram.0[0x0281] = 0x99;
        for _ in 0..2 { cpu.step(&mut ram); }
        assert_eq!(cpu.a, 0x99);
    }

    #[test]
    fn reset_vector_works() {
        let (cpu, _) = run(&[0xEA], 0);
        assert_eq!(cpu.pc, 0x8000);
    }

    #[test]
    fn jmp_indirect_page_bug() {
        // JMP ($07FF) with $07FF/$0800 set; bug reads $07FF and $0700.
        let (mut cpu, mut ram) = cpu_with(&[0x6C, 0xFF, 0x07, 0x00]);
        ram.0[0x07FF] = 0x34;
        ram.0[0x0800] = 0x12; // ignored due to the bug
        ram.0[0x0700] = 0x56;
        cpu.step(&mut ram);
        assert_eq!(cpu.pc, 0x5634);
    }

    #[test]
    fn cycle_counts_match_reference() {
        // LDA #$10 = 2 cycles, STA $2007 (abs) = 4, LDA $1234,X = 4
        let (mut cpu, mut ram) = cpu_with(&[0xA9, 0x10, 0x8D, 0x07, 0x20, 0xBD, 0x34, 0x12, 0x00]);
        assert_eq!(cpu.step(&mut ram), 2);
        assert_eq!(cpu.step(&mut ram), 4);
        assert_eq!(cpu.step(&mut ram), 4);
    }
}
