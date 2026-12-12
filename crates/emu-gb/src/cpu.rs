//! SM83 (GB-Z80) CPU (placeholder).
//!
//! Only the register model and the post-boot entry point: a future
//! contributor implements the instruction set here. `step` always returns
//! [`Step::Unimplemented`].

#[derive(Debug)]
pub enum Step {
    Ran(u8),
    Unimplemented,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Sm83 {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub sp: u16,
    pub pc: u16,
    pub ime: bool,
    pub halted: bool,
}

impl Sm83 {
    /// Post-boot state: the BIOS has run and control lands at $100 with
    /// interrupts disabled. (The real boot sequence is a later layer.)
    pub const ENTRY: u16 = 0x0100;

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
        let mut cpu = Sm83::new();
        cpu.reset();
        assert_eq!(cpu.pc, Sm83::ENTRY);
        assert!(!cpu.ime);
    }

    #[test]
    fn step_is_unimplemented() {
        let mut cpu = Sm83::new();
        assert!(matches!(cpu.step(), Step::Unimplemented));
    }
}
