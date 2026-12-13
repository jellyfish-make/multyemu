//! Atari 7800 module (base).
//!
//! Today: ATARI7800 header detection, Sally register model and MARIA/RIOT
//! stubs. Nothing executes yet — see `docs/ROADMAP.md` for the intended
//! layer order (6502 core reused from emu-nes, MARIA display lists, TIA
//! audio, per-game profiles).
//!
//! The placeholder framebuffer is 320×228, MARIA's maximum mode; games
//! drive their own visible area, like on the 2600.

pub mod cart;
pub mod chips;
pub mod cpu;

use cart::RomInfo;
use chips::{Maria, Riot};
use cpu::Sally;
use emu_core::{Emulator, Frame, InputState};

pub const SCREEN_W: usize = 320;
pub const SCREEN_H: usize = 228;

pub struct Atari7800 {
    cpu: Sally,
    maria: Maria,
    riot: Riot,
    info: Option<RomInfo>,
    frame: Frame,
}

impl Atari7800 {
    pub fn new() -> Self {
        let mut frame = Frame::new(SCREEN_W as u32, SCREEN_H as u32);
        for px in frame.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[24, 24, 48, 0xFF]);
        }
        Self {
            cpu: Sally::new(),
            maria: Maria::new(),
            riot: Riot::new(),
            info: None,
            frame,
        }
    }
}

impl Default for Atari7800 {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for Atari7800 {
    fn name(&self) -> &'static str {
        "Atari 7800"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        if rom.len() < 0x1000 {
            return Err("ROM troppo piccola per un'cartuccia 7800".to_string());
        }
        self.info = RomInfo::from_bytes(rom);
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        self.cpu.reset();
        self.maria = Maria::new();
        self.riot = Riot::new();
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

    fn rom_with_header() -> Vec<u8> {
        let mut rom = vec![0u8; 0x8000];
        let n = rom.len();
        let head = &mut rom[n - 128..];
        head[0] = 0x03;
        head[1..10].copy_from_slice(b"ATARI7800");
        head[10..19].copy_from_slice(b"FOODFIGHT");
        rom
    }

    #[test]
    fn loads_and_boots() {
        let mut a78 = Atari7800::new();
        assert!(a78.load_rom(&rom_with_header()).is_ok());
        assert_eq!(a78.name(), "Atari 7800");
        assert_eq!(a78.cpu.pc, Sally::VECTOR_RESET);
        assert_eq!(
            a78.info.as_ref().unwrap().title,
            "FOODFIGHT"
        );
        assert_eq!(a78.frame().pixels.len(), SCREEN_W * SCREEN_H * 4);
    }

    #[test]
    fn headerless_rom_still_loads() {
        let mut a78 = Atari7800::new();
        assert!(a78.load_rom(&vec![0u8; 0x4000]).is_ok());
        assert!(a78.info.is_none());
    }

    #[test]
    fn rejects_tiny_rom() {
        let mut a78 = Atari7800::new();
        assert!(a78.load_rom(&[0u8; 16]).is_err());
    }
}
