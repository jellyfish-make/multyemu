//! Toshiba TLCS-900H CPU (placeholder).
//!
//! 16-bit mixed core with 8/16/32-bit register views. Only the register
//! model: a future contributor implements the instruction set here.
//! `step` always returns [`Step::Unimplemented`].

#[derive(Debug)]
pub enum Step {
    Ran(u8),
    Unimplemented,
}

/// The 32-bit base registers; 8/16-bit views index into these.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tlcs900H {
    pub gr: [u32; 8],
    pub pc: u32,
    pub sp: u32,
    pub sr: u16,
}

impl Tlcs900H {
    /// The reset vector lives in the first words of the ROM map.
    pub const VECTOR_RESET: u32 = 0x0000_0000;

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
    fn reset_lands_at_vector() {
        let mut cpu = Tlcs900H::new();
        cpu.reset();
        assert_eq!(cpu.pc, Tlcs900H::VECTOR_RESET);
    }

    #[test]
    fn step_is_unimplemented() {
        let mut cpu = Tlcs900H::new();
        assert!(matches!(cpu.step(), Step::Unimplemented));
    }
}
