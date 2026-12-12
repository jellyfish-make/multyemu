//! NES Audio Processing Unit.
//!
//! Placeholder for now: registers accept writes (so games don't hang waiting
//! on the frame counter) but produce no samples yet.

pub struct Apu;

impl Apu {
    pub fn new() -> Self {
        Self
    }

    pub fn reset(&mut self) {}

    pub fn write(&mut self, _addr: u16, _val: u8) {}

    pub fn read_status(&self) -> u8 {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_writes() {
        let mut apu = Apu::new();
        apu.write(0x4000, 0xFF);
        apu.write(0x4017, 0xC0);
        assert_eq!(apu.read_status(), 0);
    }
}
