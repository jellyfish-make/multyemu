//! ARM7TDMI CPU (foundation).
//!
//! Register file, condition codes and the ARM branch instructions (B/BL).
//! Everything else returns [`Step::Unimplemented`] and leaves the PC
//! unchanged, so the emulator halts at the first instruction it cannot run
//! and a future contributor knows exactly where to continue.
//!
//! Simplified PC model: `r[15]` holds the address of the instruction being
//! executed. Branch targets use the real ARM math (pc + 8 + offset*4) and
//! BL saves pc + 4 in the link register, matching the chip's pipeline.

pub enum Step {
    /// Instruction executed in the given number of cycles (approximate).
    Ran(u8),
    /// Instruction not implemented yet; PC is untouched.
    Unimplemented,
}

pub struct Arm7TDMI {
    pub r: [u32; 16],
    pub cpsr: u32,
}

/// Memory visible to the CPU.
pub trait Bus {
    fn read32(&mut self, addr: u32) -> u32;
    fn write32(&mut self, addr: u32, val: u32);
}

impl Arm7TDMI {
    pub fn new() -> Self {
        Self { r: [0; 16], cpsr: 0 }
    }

    pub fn reset(&mut self, entry: u32) {
        self.r = [0; 16];
        self.cpsr = 0;
        self.r[15] = entry;
    }

    pub fn step(&mut self, bus: &mut dyn Bus) -> Step {
        let instr = bus.read32(self.r[15]);
        let cond = instr >> 28;

        match cond {
            0xE => {}
            _ => return Step::Unimplemented,
        }

        match (instr >> 25) & 0x7 {
            0b101 => {
                // B / BL
                let off = ((instr & 0x00FF_FFFF) as i32) << 8 >> 8;
                let link = instr & (1 << 24) != 0;
                if link {
                    self.r[14] = self.r[15].wrapping_add(4);
                }
                self.r[15] = self.r[15].wrapping_add(8).wrapping_add((off << 2) as u32);
                Step::Ran(3)
            }
            _ => Step::Unimplemented,
        }
    }
}

impl Default for Arm7TDMI {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Mem(HashMap<u32, u32>);

    impl Bus for Mem {
        fn read32(&mut self, addr: u32) -> u32 {
            *self.0.get(&addr).unwrap_or(&0)
        }
        fn write32(&mut self, _addr: u32, _val: u32) {}
    }

    #[test]
    fn branch_adds_offset() {
        // B +1 instruction (offset 0): target = pc + 8
        let mut cpu = Arm7TDMI::new();
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xEA00_0000)]));
        assert!(matches!(cpu.step(&mut mem), Step::Ran(_)));
        assert_eq!(cpu.r[15], 0x0800_0008);
    }

    #[test]
    fn bl_saves_return_address() {
        // BL +2 instructions
        let mut cpu = Arm7TDMI::new();
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xEB00_0001)]));
        cpu.step(&mut mem);
        assert_eq!(cpu.r[14], 0x0800_0004);
        assert_eq!(cpu.r[15], 0x0800_000C);
    }

    #[test]
    fn backward_branch_works() {
        // B -2 instructions (infinite loop): 0xEAFFFFFE
        let mut cpu = Arm7TDMI::new();
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xEAFF_FFFE)]));
        cpu.step(&mut mem);
        assert_eq!(cpu.r[15], 0x0800_0000);
    }

    #[test]
    fn unimplemented_conditional_stops() {
        let mut cpu = Arm7TDMI::new();
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0x0A00_0000)])); // BEQ
        assert!(matches!(cpu.step(&mut mem), Step::Unimplemented));
        assert_eq!(cpu.r[15], 0x0800_0000);
    }
}
