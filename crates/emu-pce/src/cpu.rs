//! Hudson Soft HuC6280 CPU (placeholder).
//!
//! A 6502 derivative with memory-mapping registers (MPR), timers and a
//! PSG/audio block on chip. Only the register model: a future contributor
//! implements the instruction set here (much can be learned from the 6502
//! of emu-nes). `step` always returns [`Step::Unimplemented`].

#[derive(Debug)]
pub enum Step {
    Ran(u8),
    Unimplemented,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct HuC6280 {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub s: u8,
    pub pc: u16,
    pub p: u8,
    pub mpr: [u8; 8],
}

impl HuC6280 {
    /// Reset vector lives at $FFFE in bank 7 (mapped by MPR7 at reset).
    pub const ENTRY: u16 = 0xFFFE;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
        self.pc = Self::ENTRY;
    }

    pub fn step(&mut self) -> Step {
        Step::Unimplemented
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_lands_at_vector() {
        let mut cpu = HuC6280::new();
        cpu.reset();
        assert_eq!(cpu.pc, HuC6280::ENTRY);
    }

    #[test]
    fn step_is_unimplemented() {
        let mut cpu = HuC6280::new();
        assert!(matches!(cpu.step(), Step::Unimplemented));
    }
}
