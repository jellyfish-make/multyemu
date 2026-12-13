//! Neo Geo Pocket / Color module (base).
//!
//! One core for both machines: the Color adds a palette and a better
//! screen, but the ROM format and CPU are the same. Today: SNK header
//! detection and the TLCS-900H register model. Nothing executes yet —
//! see `docs/ROADMAP.md` for the intended layer order (TLCS-900H core,
//! VDC, Z80 sound co-processor, palette).

pub mod cart;
pub mod cpu;

use cart::RomInfo;
use cpu::Tlcs900H;
use emu_core::{Emulator, Frame, InputState};

pub const SCREEN_W: usize = 160;
pub const SCREEN_H: usize = 152;

pub struct Ngp {
    cpu: Tlcs900H,
    info: Option<RomInfo>,
    frame: Frame,
}

impl Ngp {
    pub fn new() -> Self {
        let mut frame = Frame::new(SCREEN_W as u32, SCREEN_H as u32);
        for px in frame.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[24, 24, 48, 0xFF]);
        }
        Self {
            cpu: Tlcs900H::new(),
            info: None,
            frame,
        }
    }
}

impl Default for Ngp {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for Ngp {
    fn name(&self) -> &'static str {
        "Neo Geo Pocket / Color"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        if rom.len() < 0x1000 {
            return Err("ROM troppo piccola per un'cartuccia Neo Geo Pocket".to_string());
        }
        self.info = RomInfo::from_bytes(rom);
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        self.cpu.reset();
    }

    fn run_frame(&mut self) {}

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn audio_samples(&self) -> &[f32] {
        &[]
    }

    fn set_input(&mut self, _player: usize, _pad: &InputState) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom_with(licence: &[u8]) -> Vec<u8> {
        let mut rom = vec![0u8; 0x10000];
        rom[0x24..0x24 + licence.len()].copy_from_slice(licence);
        rom
    }

    #[test]
    fn loads_and_boots() {
        let mut ngp = Ngp::new();
        assert!(ngp.load_rom(&rom_with(b"LICENSED BY SNK CORPORATION")).is_ok());
        assert_eq!(ngp.name(), "Neo Geo Pocket / Color");
        assert_eq!(ngp.cpu.pc, Tlcs900H::VECTOR_RESET);
        assert!(ngp.info.as_ref().unwrap().licensed);
        assert_eq!(ngp.frame().pixels.len(), SCREEN_W * SCREEN_H * 4);
    }

    #[test]
    fn headerless_rom_still_loads() {
        let mut ngp = Ngp::new();
        assert!(ngp.load_rom(&vec![0u8; 0x8000]).is_ok());
        assert!(ngp.info.is_none());
    }

    #[test]
    fn rejects_tiny_rom() {
        let mut ngp = Ngp::new();
        assert!(ngp.load_rom(&[0u8; 16]).is_err());
    }
}
