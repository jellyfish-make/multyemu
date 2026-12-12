//! PC Engine / TurboGrafx-16 module (base).
//!
//! Today: HuCard header detection (ASCII title at $0036) and the HuC6280
//! register model. Nothing executes yet — see `docs/ROADMAP.md` for the
//! intended layer order (HuC6280 core, VDC/VCE, PSG, CD-ROM² add-on).
//!
//! The placeholder framebuffer is 256×239, the standard VDC resolution;
//! most games use fewer visible lines.

pub mod cart;
pub mod cpu;

use cart::RomInfo;
use cpu::HuC6280;
use emu_core::{Emulator, Frame, InputState};

pub const SCREEN_W: usize = 256;
pub const SCREEN_H: usize = 239;

pub struct Pce {
    cpu: HuC6280,
    info: Option<RomInfo>,
    frame: Frame,
}

impl Pce {
    pub fn new() -> Self {
        let mut frame = Frame::new(SCREEN_W as u32, SCREEN_H as u32);
        for px in frame.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[24, 24, 48, 0xFF]);
        }
        Self {
            cpu: HuC6280::new(),
            info: None,
            frame,
        }
    }
}

impl Default for Pce {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for Pce {
    fn name(&self) -> &'static str {
        "PC Engine"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        if rom.len() < 0x200 {
            return Err("ROM troppo piccola per essere una HuCard".to_string());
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

    fn rom() -> Vec<u8> {
        let mut rom = vec![0u8; 0x8000];
        rom[0x36..0x3C].copy_from_slice(b"BONK'S");
        rom
    }

    #[test]
    fn loads_and_boots() {
        let mut pce = Pce::new();
        assert!(pce.load_rom(&rom()).is_ok());
        assert_eq!(pce.name(), "PC Engine");
        assert_eq!(pce.cpu.pc, HuC6280::ENTRY);
        assert_eq!(pce.info.as_ref().unwrap().title, "BONK'S");
        assert_eq!(pce.frame().pixels.len(), SCREEN_W * SCREEN_H * 4);
    }

    #[test]
    fn rejects_tiny_rom() {
        let mut pce = Pce::new();
        assert!(pce.load_rom(&[0u8; 16]).is_err());
    }
}
