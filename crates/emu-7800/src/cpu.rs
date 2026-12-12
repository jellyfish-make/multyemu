//! Atari Sally / 6502C CPU (placeholder).
//!
//! Essentially a 6502 with an extra HALT line for MARIA: the instruction
//! set can reuse the complete 6502 of emu-nes. Only the register model:
//! `step` always returns [`Step::Unimplemented`].

#[derive(Debug)]
pub enum Step {
    Ran(u8),
    Unimplemented,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Sally {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub pc: u16,
    pub p: u8,
}

impl Sally {
    /// Reset vector at $FFFC (in the cartridge's last bank).
    pub const VECTOR_RESET: u16 = 0xFFFC;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
        self.pc = Self::VECTOR_RESET;
    }

    pub fn step(&mut self) -> Step {
        Step::Unimplemented
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_points_at_vector() {
        let mut cpu = Sally::new();
        cpu.reset();
        assert_eq!(cpu.pc, Sally::VECTOR_RESET);
    }

    #[test]
    fn step_is_unimplemented() {
        let mut cpu = Sally::new();
        assert!(matches!(cpu.step(), Step::Unimplemented));
    }
}
