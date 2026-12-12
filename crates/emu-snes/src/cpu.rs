//! Ricoh 5A22 / WDC 65816 CPU register file (placeholder).
//!
//! Only the register model exists: a future contributor implements the
//! instruction set here. `step` always returns [`Step::Unimplemented`]
//! and leaves the state untouched.

#[derive(Debug)]
pub enum Step {
    Ran(u8),
    Unimplemented,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Wdc65816 {
    pub a: u16,
    pub x: u16,
    pub y: u16,
    pub sp: u16,
    pub pc: u16,
    pub dbr: u8,
    pub d: u16,
    pub pbr: u8,
    pub flags: u8,
}

impl Wdc65816 {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn step(&mut self) -> Step {
        Step::Unimplemented
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_is_unimplemented() {
        let mut cpu = Wdc65816::new();
        assert!(matches!(cpu.step(), Step::Unimplemented));
    }
}
