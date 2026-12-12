//! Hitachi SH-4 CPU (placeholder).
//!
//! Only the register model and the boot entry point: a future contributor
//! implements the instruction set here. `step` always returns
//! [`Step::Unimplemented`] and leaves the state untouched.

#[derive(Debug)]
pub enum Step {
    Ran(u8),
    Unimplemented,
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

    pub fn step(&mut self) -> Step {
        Step::Unimplemented
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_jumps_to_ip_bin_entry() {
        let mut cpu = Sh4::new();
        cpu.reset();
        assert_eq!(cpu.pc, Sh4::BOOT_ENTRY);
    }

    #[test]
    fn step_is_unimplemented() {
        let mut cpu = Sh4::new();
        assert!(matches!(cpu.step(), Step::Unimplemented));
    }
}
