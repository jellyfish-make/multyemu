//! Game Boy / Game Boy Color module (base).
//!
//! Today: cartridge header parsing with checksum and MBC detection, SM83
//! register model with the post-boot entry point ($0100). Nothing executes
//! yet — see `docs/ROADMAP.md` (SM83 core → memory bus → PPU → APU).

pub mod cart;
pub mod cpu;

use cart::Cartridge;
use cpu::Sm83;
use emu_core::{Emulator, Frame, InputState};

pub const SCREEN_W: usize = 160;
pub const SCREEN_H: usize = 144;

pub struct GameBoy {
    cpu: Sm83,
    cart: Option<Cartridge>,
    frame: Frame,
}

impl GameBoy {
    pub fn new() -> Self {
        let mut frame = Frame::new(SCREEN_W as u32, SCREEN_H as u32);
        for px in frame.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[224, 216, 176, 0xFF]);
        }
        Self {
            cpu: Sm83::new(),
            cart: None,
            frame,
        }
    }
}

impl Default for GameBoy {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for GameBoy {
    fn name(&self) -> &'static str {
        "Game Boy"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        let cart = Cartridge::from_bytes(rom).map_err(|e| e.to_string())?;
        self.cart = Some(cart);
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
        rom[0x134..0x138].copy_from_slice(b"TEST");
        let mut x = 0u8;
        for &b in &rom[0x134..=0x14C] {
            x = x.wrapping_sub(b).wrapping_sub(1);
        }
        rom[0x14D] = x;
        rom
    }

    #[test]
    fn loads_rom_and_boots_entry() {
        let mut gb = GameBoy::new();
        assert!(gb.load_rom(&rom()).is_ok());
        assert_eq!(gb.name(), "Game Boy");
        assert_eq!(gb.cpu.pc, Sm83::ENTRY);
        assert_eq!(gb.frame().pixels.len(), SCREEN_W * SCREEN_H * 4);
    }

    #[test]
    fn rejects_bad_rom() {
        let mut gb = GameBoy::new();
        assert!(gb.load_rom(&[0u8; 16]).is_err());
    }
}
