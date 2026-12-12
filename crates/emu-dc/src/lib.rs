//! Sega Dreamcast module (placeholder).
//!
//! Today: IP.BIN disc header parsing and the SH-4 foundation — register
//! model with the boot entry point ($8C008000) plus the first instructions
//! (MOV/ADD/MOV.L). Branches, delay slots and the rest come later — see
//! `docs/ROADMAP.md` for the intended layer order (SH-4 core, GD-ROM and
//! disc containers, PowerVR2, AICA).

pub mod cpu;
pub mod rom;

use cpu::Sh4;
use emu_core::{Emulator, Frame, InputState};
use rom::DiscInfo;

pub const SCREEN_W: usize = 640;
pub const SCREEN_H: usize = 480;

pub struct Dreamcast {
    cpu: Sh4,
    image: Option<Vec<u8>>,
    info: Option<DiscInfo>,
    frame: Frame,
}

impl Dreamcast {
    pub fn new() -> Self {
        let mut frame = Frame::new(SCREEN_W as u32, SCREEN_H as u32);
        for px in frame.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[24, 24, 48, 0xFF]);
        }
        Self {
            cpu: Sh4::new(),
            image: None,
            info: None,
            frame,
        }
    }

    /// Disc metadata, when an image is loaded.
    pub fn disc_info(&self) -> Option<&DiscInfo> {
        self.info.as_ref()
    }
}

impl Default for Dreamcast {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for Dreamcast {
    fn name(&self) -> &'static str {
        "Dreamcast"
    }

    fn load_rom(&mut self, image: &[u8]) -> Result<(), String> {
        let info = DiscInfo::from_bytes(image).map_err(|e| e.to_string())?;
        self.image = Some(image.to_vec());
        self.info = Some(info);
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

    fn image() -> Vec<u8> {
        let mut img = vec![b' '; 0x400];
        img[0x00..0x10].copy_from_slice(b"SEGA SEGAKATANA ");
        img[0x80..0x89].copy_from_slice(b"TESTGAME ");
        img
    }

    #[test]
    fn loads_disc_and_boots_entry() {
        let mut dc = Dreamcast::new();
        assert!(dc.load_rom(&image()).is_ok());
        assert_eq!(dc.name(), "Dreamcast");
        assert_eq!(dc.cpu.pc, Sh4::BOOT_ENTRY);
        assert_eq!(dc.disc_info().unwrap().product_name, "TESTGAME");
        assert_eq!(dc.frame().pixels.len(), SCREEN_W * SCREEN_H * 4);
    }

    #[test]
    fn rejects_bad_image() {
        let mut dc = Dreamcast::new();
        assert!(dc.load_rom(&[0u8; 16]).is_err());
        assert!(dc.load_rom(b"a gdi text file").is_err());
    }
}
