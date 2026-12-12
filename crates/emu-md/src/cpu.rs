//! Motorola 68000 CPU (placeholder).
//!
//! Only the register model and the reset vectors: a future contributor
//! implements the instruction set here. `step` always returns
//! [`Step::Unimplemented`].

#[derive(Debug)]
pub enum Step {
    Ran(u8),
    Unimplemented,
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

    pub fn step(&mut self) -> Step {
        Step::Unimplemented
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn step_is_unimplemented() {
        let mut cpu = MC68000::new();
        assert!(matches!(cpu.step(), Step::Unimplemented));
    }
}
