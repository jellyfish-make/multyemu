//! Sega Mega Drive / Genesis module (placeholder).
//!
//! Today: ROM header parsing and the 68000 register model with reset
//! vectors. Nothing executes yet — see `docs/ROADMAP.md` for the intended
//! layer order (68000 core, VDP, PSG/YM2612, controller ports).

pub mod cpu;
pub mod rom;

use cpu::MC68000;
use emu_core::{Emulator, Frame, InputState};
use rom::RomInfo;

pub const SCREEN_W: usize = 320;
pub const SCREEN_H: usize = 224;

pub struct MegaDrive {
    cpu: MC68000,
    rom: Option<Vec<u8>>,
    info: Option<RomInfo>,
    frame: Frame,
}

impl MegaDrive {
    pub fn new() -> Self {
        let mut frame = Frame::new(SCREEN_W as u32, SCREEN_H as u32);
        for px in frame.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[24, 24, 48, 0xFF]);
        }
        Self {
            cpu: MC68000::new(),
            rom: None,
            info: None,
            frame,
        }
    }
}

impl Default for MegaDrive {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for MegaDrive {
    fn name(&self) -> &'static str {
        "Mega Drive"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        let info = RomInfo::from_bytes(rom).map_err(|e| e.to_string())?;
        self.rom = Some(rom.to_vec());
        self.info = Some(info);
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        if let Some(rom) = &self.rom {
            self.cpu.reset(rom);
        }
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
        let mut rom = vec![0u8; 0x1000];
        rom[0x100..0x104].copy_from_slice(b"SEGA");
        rom[0..4].copy_from_slice(&0x00FF_0000u32.to_be_bytes());
        rom[4..8].copy_from_slice(&0x0000_0400u32.to_be_bytes());
        rom
    }

    #[test]
    fn loads_rom_and_sets_vectors() {
        let mut md = MegaDrive::new();
        assert!(md.load_rom(&rom()).is_ok());
        assert_eq!(md.name(), "Mega Drive");
        assert_eq!(md.cpu.pc, 0x0000_0400);
        assert_eq!(md.cpu.ssp, 0x00FF_0000);
        assert_eq!(md.frame().pixels.len(), SCREEN_W * SCREEN_H * 4);
    }

    #[test]
    fn rejects_bad_rom() {
        let mut md = MegaDrive::new();
        assert!(md.load_rom(&[0u8; 16]).is_err());
    }
}
