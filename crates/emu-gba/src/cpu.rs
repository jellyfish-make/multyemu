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
    fn read8(&mut self, addr: u32) -> u8;
    fn write8(&mut self, addr: u32, val: u8);
}

/// CPSR flag bits.
const N: u32 = 1 << 31;
const Z: u32 = 1 << 30;
const C: u32 = 1 << 29;
const V: u32 = 1 << 28;

/// 32-bit add with carry-in; returns (result, carry-out, overflow).
fn adc32(a: u32, b: u32, cin: bool) -> (u32, bool, bool) {
    let full = a as u64 + b as u64 + cin as u64;
    let res = full as u32;
    let carry = full > 0xFFFF_FFFF;
    let overflow = ((a ^ b) & 0x8000_0000) == 0 && ((a ^ res) & 0x8000_0000) != 0;
    (res, carry, overflow)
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
        if instr >> 28 != 0xE {
            // Conditions are a later layer: stop with PC untouched so the
            // unimplemented instruction can be identified.
            return Step::Unimplemented;
        }
        // Advance the PC past the fetched instruction. During execution the
        // real chip reads pc = instr + 8; here r15 = instr + 4, so branch
        // targets add a further 4 below.
        self.r[15] = self.r[15].wrapping_add(4);

        match (instr >> 25) & 0x7 {
            0b101 => {
                // B / BL
                let off = ((instr & 0x00FF_FFFF) as i32) << 8 >> 8;
                let link = instr & (1 << 24) != 0;
                if link {
                    self.r[14] = self.r[15];
                }
                self.r[15] = self.r[15].wrapping_add(4).wrapping_add((off << 2) as u32);
                Step::Ran(3)
            }
            0b001 => self.dp_imm(instr),
            0b000 => self.dp_reg(instr),
            0b010 => self.single_data_imm(bus, instr),
            0b011 => {
                let off = self.r[(instr & 0xF) as usize];
                self.single_data(bus, instr, off)
            }
            _ => Step::Unimplemented,
        }
    }

    fn set_nz32(&mut self, v: u32) {
        self.cpsr &= !(N | Z);
        if v & 0x8000_0000 != 0 {
            self.cpsr |= N;
        }
        if v == 0 {
            self.cpsr |= Z;
        }
    }

    fn get_c(&self) -> bool {
        self.cpsr & C != 0
    }

    fn set_cv(&mut self, carry: bool, overflow: bool) {
        self.cpsr &= !(C | V);
        if carry {
            self.cpsr |= C;
        }
        if overflow {
            self.cpsr |= V;
        }
    }

    fn alu(&self, op: u32, a: u32, b: u32, shifter_carry: bool) -> (u32, bool, bool) {
        match op {
            0x0 => (a & b, shifter_carry, false),          // AND
            0x1 => (a ^ b, shifter_carry, false),          // EOR
            0x2 => adc32(a, !b, true),                     // SUB
            0x3 => adc32(b, !a, true),                     // RSB
            0x4 => adc32(a, b, false),                     // ADD
            0x5 => adc32(a, b, self.get_c()),              // ADC
            0x6 => adc32(a, !b, self.get_c()),             // SBC
            0x7 => adc32(b, !a, self.get_c()),             // RSC
            0x8 => (a & b, shifter_carry, false),          // TST
            0x9 => (a ^ b, shifter_carry, false),          // TEQ
            0xA => adc32(a, !b, true),                     // CMP
            0xB => adc32(a, b, false),                     // CMN
            0xC => (a | b, shifter_carry, false),          // ORR
            0xD => (b, shifter_carry, false),              // MOV
            0xE => (a & !b, shifter_carry, false),         // BIC
            _ => (!b, shifter_carry, false),               // MVN
        }
    }

    /// Shared body of all data-processing forms: applies the ALU to `a` and
    /// the already-computed operand 2, updating flags and destination.
    fn dp_apply(&mut self, instr: u32, b: u32, shifter_carry: bool) -> Step {
        let op = (instr >> 21) & 0xF;
        let s = instr & (1 << 20) != 0;
        let rn = ((instr >> 16) & 0xF) as usize;
        let rd = ((instr >> 12) & 0xF) as usize;
        let a = self.r[rn];
        let cmp_like = (0x8..=0xB).contains(&op);

        let (result, carry, overflow) = self.alu(op, a, b, shifter_carry);
        if s || cmp_like {
            self.set_nz32(result);
            self.set_cv(carry, overflow);
        }
        if !cmp_like {
            self.r[rd] = result;
        }
        Step::Ran(1)
    }

    /// Data processing with immediate operand 2 (rotated 8-bit value).
    fn dp_imm(&mut self, instr: u32) -> Step {
        let rot = ((instr >> 8) & 0xF) as u32;
        let imm8 = instr & 0xFF;
        let shifted = if rot == 0 {
            imm8
        } else {
            imm8.rotate_right(rot * 2)
        };
        let shifter_carry = rot != 0 && shifted & 0x8000_0000 != 0;
        self.dp_apply(instr, shifted, shifter_carry)
    }

    /// Data processing with register operand 2, shifted by an immediate
    /// amount (LSL/LSR/ASR/ROR, RRX for rotate-by-one-with-carry).
    fn dp_reg(&mut self, instr: u32) -> Step {
        if instr & (1 << 4) != 0 {
            // Multiply, halfword transfer and similar layouts: later layer.
            return Step::Unimplemented;
        }
        let rm = (instr & 0xF) as usize;
        let amount = (instr >> 7) & 0x1F;
        let val = self.r[rm];
        let (shifted, shifter_carry) = match (instr >> 5) & 0x3 {
            0 => {
                if amount == 0 {
                    (val, false)                                     // LSL #0
                } else {
                    (val << amount, val & (1 << (32 - amount)) != 0) // LSL
                }
            }
            1 => {
                if amount == 0 {
                    (0, val & 0x8000_0000 != 0)                      // LSR #32
                } else {
                    (val >> amount, val & (1 << (amount - 1)) != 0)  // LSR
                }
            }
            2 => {
                if amount == 0 {
                    // ASR #32: all bits become the sign bit
                    (0xFFFF_FFFF * (val >> 31), val & 0x8000_0000 != 0)
                } else {
                    ((((val as i32) >> amount) as u32), val & (1 << (amount - 1)) != 0)
                }
            }
            3 => {
                if amount == 0 {
                    // RRX: rotate right one through the carry
                    let cin = self.get_c();
                    (((cin as u32) << 31) | (val >> 1), val & 1 != 0)
                } else {
                    // ROR
                    (val.rotate_right(amount), val & (1 << (amount - 1)) != 0)
                }
            }
            _ => unreachable!(),
        };
        self.dp_apply(instr, shifted, shifter_carry)
    }

    /// Single data transfer (LDR/STR) with immediate offset, word or byte.
    fn single_data_imm(&mut self, bus: &mut dyn Bus, instr: u32) -> Step {
        self.single_data(bus, instr, instr & 0xFFF)
    }

    fn single_data(&mut self, bus: &mut dyn Bus, instr: u32, off: u32) -> Step {
        let rn = ((instr >> 16) & 0xF) as usize;
        let rd = ((instr >> 12) & 0xF) as usize;
        let up = instr & (1 << 23) != 0;
        let byte = instr & (1 << 22) != 0;
        let writeback = instr & (1 << 21) != 0;
        let pre = instr & (1 << 24) != 0;
        let load = instr & (1 << 20) != 0;
        let base = self.r[rn];
        let off = if up { off } else { off.wrapping_neg() };
        let addr = if pre { base.wrapping_add(off) } else { base };

        if load {
            let val = if byte {
                bus.read8(addr) as u32
            } else {
                bus.read32(addr)
            };
            if rd != 15 {
                self.r[rd] = val;
            }
        } else if byte {
            bus.write8(addr, self.r[rd] as u8);
        } else {
            bus.write32(addr, self.r[rd]);
        }

        if !pre {
            self.r[rn] = base.wrapping_add(off);
        } else if writeback {
            self.r[rn] = addr;
        }
        Step::Ran(3)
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
        fn write32(&mut self, addr: u32, val: u32) {
            self.0.insert(addr, val);
        }
        fn read8(&mut self, addr: u32) -> u8 {
            let w = self.read32(addr & !3);
            (w >> ((addr & 3) * 8)) as u8
        }
        fn write8(&mut self, addr: u32, val: u8) {
            let a = addr & !3;
            let old = self.read32(a);
            let shift = (addr & 3) * 8;
            let mask = !(0xFFu32 << shift);
            self.write32(a, (old & mask) | ((val as u32) << shift));
        }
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

    #[test]
    fn mov_immediate() {
        // MOV R0, #0x42
        let mut cpu = Arm7TDMI::new();
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xE3A0_0042)]));
        assert!(matches!(cpu.step(&mut mem), Step::Ran(_)));
        assert_eq!(cpu.r[0], 0x42);
    }

    #[test]
    fn mov_immediate_rotated() {
        // MOV R0, #0x01, ROR 16*... rot=8: value 0x01 ror 16 = 0x0001_0000
        let mut cpu = Arm7TDMI::new();
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xE3A0_0801)])); // rot=8 -> ror 16
        cpu.step(&mut mem);
        assert_eq!(cpu.r[0], 0x0001_0000);
    }

    #[test]
    fn adds_sets_carry_and_overflow() {
        // MOV R1, #0xFF ror 0? use MOV R1, #0x7F... encode directly:
        // ADDS R1, R1, #1 with R1 = 0x7FFF_FFFF -> overflow
        let mut cpu = Arm7TDMI::new();
        cpu.r[1] = 0x7FFF_FFFF;
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xE291_1001)]));
        cpu.step(&mut mem);
        assert_eq!(cpu.r[1], 0x8000_0000);
        assert_eq!(cpu.cpsr & V, V);
        assert_eq!(cpu.cpsr & N, N);
        assert_eq!(cpu.cpsr & C, 0);
    }

    #[test]
    fn subs_borrow_clears_carry() {
        // SUBS R0, R0, #1 with R0 = 0 -> 0xFFFFFFFF, C clear, N set
        let mut cpu = Arm7TDMI::new();
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xE250_0001)]));
        cpu.step(&mut mem);
        assert_eq!(cpu.r[0], 0xFFFF_FFFF);
        assert_eq!(cpu.cpsr & C, 0);
        assert_eq!(cpu.cpsr & N, N);
        assert_eq!(cpu.cpsr & Z, 0);
    }

    #[test]
    fn cmp_sets_zero_flag() {
        // CMP R0, #5 with R0 = 5 -> Z set, C set (no borrow)
        let mut cpu = Arm7TDMI::new();
        cpu.r[0] = 5;
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xE350_0005)]));
        cpu.step(&mut mem);
        assert_eq!(cpu.cpsr & Z, Z);
        assert_eq!(cpu.cpsr & C, C);
        assert_eq!(cpu.r[0], 5);
    }

    #[test]
    fn mvn_inverts() {
        // MVNS R0, #0 -> 0xFFFFFFFF with flags
        let mut cpu = Arm7TDMI::new();
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xE3F0_0000)]));
        cpu.step(&mut mem);
        assert_eq!(cpu.r[0], 0xFFFF_FFFF);
        assert_eq!(cpu.cpsr & N, N);
    }

    #[test]
    fn str_then_ldr_roundtrip() {
        let mut cpu = Arm7TDMI::new();
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::new());
        let prog = [
            0xE3A0_2402u32, // MOV R2, #0x02000000 (imm 2, ror 8)
            0xE3A0_1037,    // MOV R1, #0x37
            0xE582_1000,    // STR R1, [R2]
            0xE3A0_1000,    // MOV R1, #0
            0xE592_0000,    // LDR R0, [R2]
        ];
        for (i, &instr) in prog.iter().enumerate() {
            mem.0.insert(0x0800_0000 + i as u32 * 4, instr);
        }
        for _ in 0..4 {
            cpu.step(&mut mem);
        }
        assert_eq!(cpu.r[2], 0x0200_0000);
        assert_eq!(mem.0.get(&0x0200_0000), Some(&0x37));
        cpu.step(&mut mem);
        assert_eq!(cpu.r[0], 0x37);
    }

    #[test]
    fn add_register_operand() {
        // ADD R0, R1, R2
        let mut cpu = Arm7TDMI::new();
        cpu.r[1] = 2;
        cpu.r[2] = 3;
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xE081_0002)]));
        cpu.step(&mut mem);
        assert_eq!(cpu.r[0], 5);
    }

    #[test]
    fn mov_register_shifted_left() {
        // MOV R0, R1, LSL #2
        let mut cpu = Arm7TDMI::new();
        cpu.r[1] = 3;
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xE1A0_0101)]));
        cpu.step(&mut mem);
        assert_eq!(cpu.r[0], 12);
    }

    #[test]
    fn adds_register_sets_carry_and_zero() {
        // ADDS R0, R1, R2 with 0xFFFFFFFF + 1
        let mut cpu = Arm7TDMI::new();
        cpu.r[1] = 0xFFFF_FFFF;
        cpu.r[2] = 1;
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xE091_0002)]));
        cpu.step(&mut mem);
        assert_eq!(cpu.r[0], 0);
        assert_eq!(cpu.cpsr & C, C);
        assert_eq!(cpu.cpsr & Z, Z);
    }

    #[test]
    fn strb_and_ldrb() {
        let mut cpu = Arm7TDMI::new();
        cpu.r[1] = 0x0000_00AB;
        cpu.r[2] = 0x0300_0010;
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::new());
        mem.0.insert(0x0800_0000, 0xE5C2_1000); // STRB R1, [R2]
        cpu.step(&mut mem);
        assert_eq!(mem.read8(0x0300_0010), 0xAB);
        mem.0.insert(0x0800_0004, 0xE5D2_0000); // LDRB R0, [R2]
        cpu.step(&mut mem);
        assert_eq!(cpu.r[0], 0xAB);
    }

    #[test]
    fn str_and_ldr_with_register_offset() {
        // STR R1, [R2, R3] then LDR R0, [R2, R3]
        let mut cpu = Arm7TDMI::new();
        cpu.r[1] = 0x1234;
        cpu.r[2] = 0x0200_0000;
        cpu.r[3] = 0x10;
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xE782_1003)]));
        cpu.step(&mut mem);
        assert_eq!(mem.0.get(&0x0200_0010), Some(&0x1234));
        mem.0.insert(0x0800_0004, 0xE792_0003);
        cpu.step(&mut mem);
        assert_eq!(cpu.r[0], 0x1234);
    }

    #[test]
    fn multiply_group_is_unimplemented() {
        // MUL R0, R1, R2 has bit 4 set inside group 000
        let mut cpu = Arm7TDMI::new();
        cpu.r[15] = 0x0800_0000;
        let mut mem = Mem(HashMap::from([(0x0800_0000, 0xE003_0291)]));
        assert!(matches!(cpu.step(&mut mem), Step::Unimplemented));
    }
}
