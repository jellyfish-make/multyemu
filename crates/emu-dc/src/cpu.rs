//! Hitachi SH-4 CPU (foundation).
//!
//! First instructions: MOV #imm (0xE), ADD Rm,Rn (0x300C), ADD #imm (0x7),
//! MOV.L Rm,@Rn (0x2002) and MOV.L @Rm,Rn (0x6002). Branches and delay slots
//! come later: `step` stops at the first unknown instruction with PC left on
//! it, so the stop point stays identifiable.

#[derive(Debug)]
pub enum Step {
    Ran(u8),
    Unimplemented,
}

/// Memory visible to the CPU.
pub trait Bus {
    fn read16(&mut self, addr: u32) -> u16;
    fn read32(&mut self, addr: u32) -> u32;
    fn write32(&mut self, addr: u32, val: u32);
}

/// SH-4 privileged/user register model (superset used by the Dreamcast).
#[derive(Debug, Clone, Copy, Default)]
pub struct Sh4 {
    pub r: [u32; 16],
    pub pc: u32,
    pub pr: u32,
    pub sr: u32,
    pub gbr: u32,
    pub vbr: u32,
    pub mach: u32,
    pub macl: u32,
}

impl Sh4 {
    /// The BIOS copies IP.BIN at $8C008000 and jumps there.
    pub const BOOT_ENTRY: u32 = 0x8C00_8000;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
        self.pc = Self::BOOT_ENTRY;
    }

    pub fn step(&mut self, bus: &mut dyn Bus) -> Step {
        let instr = bus.read16(self.pc);
        let n = ((instr >> 8) & 0xF) as usize;
        let m = ((instr >> 4) & 0xF) as usize;
        // Advance PC past the fetched instruction.
        self.pc = self.pc.wrapping_add(2);

        match instr >> 12 {
            0xE => {
                // MOV #imm, Rn (sign-extended)
                self.r[n] = (instr & 0xFF) as i8 as i32 as u32;
                Step::Ran(1)
            }
            0x3 if instr & 0xF == 0xC => {
                // ADD Rm, Rn
                self.r[n] = self.r[n].wrapping_add(self.r[m]);
                Step::Ran(1)
            }
            0x7 => {
                // ADD #imm, Rn (sign-extended)
                let imm = (instr & 0xFF) as i8 as i32 as u32;
                self.r[n] = self.r[n].wrapping_add(imm);
                Step::Ran(1)
            }
            0x2 if instr & 0xF == 0x2 => {
                // MOV.L Rm, @Rn
                bus.write32(self.r[n], self.r[m]);
                Step::Ran(1)
            }
            0x6 if instr & 0xF == 0x2 => {
                // MOV.L @Rm, Rn
                self.r[n] = bus.read32(self.r[m]);
                Step::Ran(1)
            }
            _ => {
                // Leave PC on the unimplemented instruction.
                self.pc = self.pc.wrapping_sub(2);
                Step::Unimplemented
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Mem(HashMap<u32, u32>);

    impl Bus for Mem {
        fn read16(&mut self, addr: u32) -> u16 {
            self.read32(addr & !1) as u16
        }
        fn read32(&mut self, addr: u32) -> u32 {
            *self.0.get(&addr).unwrap_or(&0)
        }
        fn write32(&mut self, addr: u32, val: u32) {
            self.0.insert(addr, val);
        }
    }

    #[test]
    fn reset_jumps_to_ip_bin_entry() {
        let mut cpu = Sh4::new();
        cpu.reset();
        assert_eq!(cpu.pc, Sh4::BOOT_ENTRY);
    }

    #[test]
    fn mov_immediate_sign_extends() {
        let mut cpu = Sh4::new();
        cpu.pc = 0x8C00_8000;
        let mut mem = Mem(HashMap::from([(0x8C00_8000, 0xE0FF)])); // MOV #-1, R0
        cpu.step(&mut mem);
        assert_eq!(cpu.r[0], 0xFFFF_FFFF);
        assert_eq!(cpu.pc, 0x8C00_8002);
    }

    #[test]
    fn add_register_and_immediate() {
        let mut cpu = Sh4::new();
        cpu.r[1] = 5;
        cpu.r[2] = 2;
        cpu.pc = 0x8C00_8000;
        let mut mem = Mem(HashMap::from([
            (0x8C00_8000, 0x312C), // ADD R2, R1
            (0x8C00_8002, 0x7103), // ADD #3, R1
        ]));
        cpu.step(&mut mem);
        assert_eq!(cpu.r[1], 7);
        cpu.step(&mut mem);
        assert_eq!(cpu.r[1], 10);
    }

    #[test]
    fn movl_store_and_load() {
        let mut cpu = Sh4::new();
        cpu.pc = 0x8C00_8000;
        cpu.r[1] = 0x1234;
        cpu.r[2] = 0x8C00_9000;
        let mut mem = Mem(HashMap::from([(0x8C00_8000, 0x2212)])); // MOV.L R1, @R2
        cpu.step(&mut mem);
        assert_eq!(mem.0.get(&0x8C00_9000), Some(&0x1234));
        cpu.r[1] = 0;
        mem.0.insert(0x8C00_8002, 0x6122); // MOV.L @R2, R1
        cpu.pc = 0x8C00_8002;
        cpu.step(&mut mem);
        assert_eq!(cpu.r[1], 0x1234);
    }

    #[test]
    fn unimplemented_stops_with_pc_on_instruction() {
        let mut cpu = Sh4::new();
        cpu.pc = 0x8C00_8000;
        let mut mem = Mem(HashMap::from([(0x8C00_8000, 0x0009)])); // NOP = later layer
        assert!(matches!(cpu.step(&mut mem), Step::Unimplemented));
        assert_eq!(cpu.pc, 0x8C00_8000);
    }
}
