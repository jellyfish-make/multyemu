//! Zilog Z80 CPU (placeholder).
//!
//! Only the register model: a future contributor implements the instruction
//! set here. `step` always returns [`Step::Unimplemented`].

#[derive(Debug)]
pub enum Step {
    Ran(u8),
    Unimplemented,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Z80 {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub ix: u16,
    pub iy: u16,
    pub sp: u16,
    pub pc: u16,
    pub i: u8,
    pub r: u8,
    pub im: u8,
    pub iff1: bool,
    pub iff2: bool,
}

impl Z80 {
    /// The SMS starts execution at $0000 (the reset vector).
    pub const ENTRY: u16 = 0x0000;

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
    fn reset_lands_at_entry() {
        let mut cpu = Z80::new();
        cpu.reset();
        assert_eq!(cpu.pc, Z80::ENTRY);
    }

    #[test]
    fn step_is_unimplemented() {
        let mut cpu = Z80::new();
        assert!(matches!(cpu.step(), Step::Unimplemented));
    }
}
