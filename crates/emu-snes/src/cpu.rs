//! Ricoh 5A22 / WDC 65816 CPU (foundation).
//!
//! The chip boots in emulation mode (8-bit A/X/Y), so that is the correct
//! first layer: LDA/STA in immediate, direct-page and absolute addressing,
//! INX/DEX, JMP and BRA, with N/Z flags. Wider registers, native mode and
//! the rest of the instruction set come later. `step` stops at the first
//! opcode it cannot run with PC pointing at the opcode.

#[derive(Debug)]
pub enum Step {
    Ran(u8),
    Unimplemented,
}

/// Memory visible to the CPU (byte-addressed, 24-bit bus).
pub trait Bus {
    fn read8(&mut self, addr: u32) -> u8;
    fn write8(&mut self, addr: u32, val: u8);
}

/// P register flag bits (negative, zero; the rest come with later layers).
const N: u8 = 0x80;
const Z: u8 = 0x02;

#[derive(Debug, Clone, Copy)]
pub struct Wdc65816 {
    pub a: u16,
    pub x: u16,
    pub y: u16,
    pub sp: u16,
    pub pc: u16,
    pub dbr: u8,
    pub d: u16,
    pub pbr: u8,
    pub p: u8,
}

impl Wdc65816 {
    pub fn new() -> Self {
        Self::default()
    }

    fn bank(&self, reg: u8) -> u32 {
        (reg as u32) << 16
    }

    fn fetch8(&mut self, bus: &mut dyn Bus) -> u8 {
        let v = bus.read8(self.bank(self.pbr) | self.pc as u32);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    fn fetch16(&mut self, bus: &mut dyn Bus) -> u16 {
        let lo = self.fetch8(bus) as u16;
        let hi = self.fetch8(bus) as u16;
        lo | (hi << 8)
    }

    fn set_nz8(&mut self, v: u8) {
        self.p = (self.p | N | Z) & !(N | Z);
        if v & 0x80 != 0 {
            self.p |= N;
        }
        if v == 0 {
            self.p |= Z;
        }
    }

    pub fn step(&mut self, bus: &mut dyn Bus) -> Step {
        let op = bus.read8(self.bank(self.pbr) | self.pc as u32);
        // Point PC at the operand bytes (or the next instruction).
        self.pc = self.pc.wrapping_add(1);
        match op {
            0xA9 => {
                // LDA #imm8
                let imm = self.fetch8(bus);
                self.a = imm as u16;
                self.set_nz8(imm);
                Step::Ran(2)
            }
            0xA5 => {
                // LDA dp
                let off = self.fetch8(bus);
                self.a = bus.read8(self.d.wrapping_add(off as u16) as u32) as u16;
                self.set_nz8(self.a as u8);
                Step::Ran(4)
            }
            0xAD => {
                // LDA abs
                let addr = self.fetch16(bus);
                self.a = bus.read8(self.bank(self.dbr) | addr as u32) as u16;
                self.set_nz8(self.a as u8);
                Step::Ran(5)
            }
            0x85 => {
                // STA dp
                let off = self.fetch8(bus);
                bus.write8(self.d.wrapping_add(off as u16) as u32, self.a as u8);
                Step::Ran(4)
            }
            0x8D => {
                // STA abs
                let addr = self.fetch16(bus);
                bus.write8(self.bank(self.dbr) | addr as u32, self.a as u8);
                Step::Ran(5)
            }
            0xE8 => {
                // INX (8-bit X in emulation mode)
                self.x = (self.x.wrapping_add(1)) & 0xFF;
                self.set_nz8(self.x as u8);
                Step::Ran(2)
            }
            0xCA => {
                // DEX (8-bit X in emulation mode)
                self.x = (self.x.wrapping_sub(1)) & 0xFF;
                self.set_nz8(self.x as u8);
                Step::Ran(2)
            }
            0x4C => {
                // JMP abs (within the program bank)
                let addr = self.fetch16(bus);
                self.pc = addr;
                Step::Ran(3)
            }
            0x80 => {
                // BRA rel8
                let off = self.fetch8(bus) as i8;
                self.pc = self.pc.wrapping_add(off as i16 as u16);
                Step::Ran(3)
            }
            _ => {
                // Leave PC on the unimplemented opcode (principle of the
                // project: the stop point is always identifiable).
                self.pc = self.pc.wrapping_sub(1);
                Step::Unimplemented
            }
        }
    }
}

impl Default for Wdc65816 {
    fn default() -> Self {
        Self {
            a: 0,
            x: 0,
            y: 0,
            sp: 0x01FF,
            pc: 0,
            dbr: 0,
            d: 0,
            pbr: 0,
            p: 0x34, // I/D set: power-up state in emulation mode
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Mem(HashMap<u32, u8>);

    impl Bus for Mem {
        fn read8(&mut self, addr: u32) -> u8 {
            *self.0.get(&addr).unwrap_or(&0)
        }
        fn write8(&mut self, addr: u32, val: u8) {
            self.0.insert(addr, val);
        }
    }

    fn run(cpu: &mut Wdc65816, mem: &mut Mem, n: usize) {
        for _ in 0..n {
            match cpu.step(mem) {
                Step::Ran(_) => {}
                Step::Unimplemented => panic!("hit unimplemented opcode at {:04X}", cpu.pc),
            }
        }
    }

    #[test]
    fn lda_imm_sets_flags() {
        let mut cpu = Wdc65816::new();
        let mut mem = Mem(HashMap::from([(0, 0xA9), (1, 0x42)]));
        run(&mut cpu, &mut mem, 1);
        assert_eq!(cpu.a, 0x42);
        assert_eq!(cpu.p & (N | Z), 0);
        mem.0.insert(0x0002, 0xA9);
        mem.0.insert(0x0003, 0x00);
        run(&mut cpu, &mut mem, 1);
        assert_eq!(cpu.p & Z, Z);
    }

    #[test]
    fn lda_sta_abs_roundtrip() {
        let mut cpu = Wdc65816::new();
        let prog = [
            0xA9u8, 0x37, // LDA #$37
            0x8D, 0x00, 0x20, // STA $2000
            0xA9, 0x00, // LDA #$00
            0xAD, 0x00, 0x20, // LDA $2000
        ];
        let mut mem = Mem(HashMap::new());
        for (i, &b) in prog.iter().enumerate() {
            mem.0.insert(i as u32, b);
        }
        run(&mut cpu, &mut mem, 4);
        assert_eq!(cpu.a, 0x37);
        assert_eq!(mem.0.get(&0x2000), Some(&0x37));
    }

    #[test]
    fn lda_direct_page() {
        let mut cpu = Wdc65816::new();
        cpu.d = 0x0200;
        let prog = [0xA9u8, 0x5A, 0x85, 0x10, 0xA9, 0x00, 0xA5, 0x10];
        let mut mem = Mem(HashMap::new());
        for (i, &b) in prog.iter().enumerate() {
            mem.0.insert(i as u32, b);
        }
        run(&mut cpu, &mut mem, 4);
        assert_eq!(cpu.a, 0x5A);
        assert_eq!(mem.0.get(&0x0210), Some(&0x5A));
    }

    #[test]
    fn inx_wraps_in_emulation_mode() {
        let mut cpu = Wdc65816::new();
        cpu.x = 0xFF;
        let mut mem = Mem(HashMap::from([(0, 0xE8)]));
        run(&mut cpu, &mut mem, 1);
        assert_eq!(cpu.x, 0);
        assert_eq!(cpu.p & Z, Z);
    }

    #[test]
    fn jmp_absolute() {
        let mut cpu = Wdc65816::new();
        let mut mem = Mem(HashMap::from([(0, 0x4C), (1, 0x05), (2, 0x80)]));
        run(&mut cpu, &mut mem, 1);
        assert_eq!(cpu.pc, 0x8005);
    }

    #[test]
    fn bra_skips_forward() {
        let mut cpu = Wdc65816::new();
        let prog = [
            0x80u8, 0x02, // BRA +2 (skips the next two bytes)
            0x00, 0x00, // (would be BRK: unimplemented)
            0xA9, 0x01, // LDA #$01
        ];
        let mut mem = Mem(HashMap::new());
        for (i, &b) in prog.iter().enumerate() {
            mem.0.insert(i as u32, b);
        }
        run(&mut cpu, &mut mem, 2);
        assert_eq!(cpu.a, 1);
    }

    #[test]
    fn unimplemented_stops_with_pc_on_opcode() {
        let mut cpu = Wdc65816::new();
        let mut mem = Mem(HashMap::from([(0, 0x00)])); // BRK
        assert!(matches!(cpu.step(&mut mem), Step::Unimplemented));
        assert_eq!(cpu.pc, 0);
    }
}
