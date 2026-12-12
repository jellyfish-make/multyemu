//! Super Nintendo module (base).
//!
//! Today: ROM detection (LoROM / HiROM, checksum-validated) and the 65816
//! foundation — emulation-mode subset (LDA/STA, INX/DEX, JMP, BRA) with N/Z
//! flags. See `docs/ROADMAP.md` for the intended layer order (wider 65816
//! core, PPU modes 0-7, APU/DSP, DMA).

pub mod cart;
pub mod cpu;

use cart::Cartridge;
use cpu::Wdc65816;
use emu_core::{Emulator, Frame, InputState};

pub const SCREEN_W: usize = 256;
pub const SCREEN_H: usize = 224;

pub struct Snes {
    cart: Option<Cartridge>,
    cpu: Wdc65816,
    wram: Vec<u8>,
    frame: Frame,
}

impl Snes {
    pub fn new() -> Self {
        let mut frame = Frame::new(SCREEN_W as u32, SCREEN_H as u32);
        for px in frame.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[24, 24, 48, 0xFF]);
        }
        Self {
            cart: None,
            cpu: Wdc65816::new(),
            wram: vec![0; 0x20000],
            frame,
        }
    }

    /// CPU register model (placeholder; will drive execution later).
    pub fn cpu(&self) -> &Wdc65816 {
        &self.cpu
    }
}

impl Default for Snes {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for Snes {
    fn name(&self) -> &'static str {
        "SNES"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        let cart = Cartridge::from_bytes(rom).map_err(|e| e.to_string())?;
        self.cart = Some(cart);
        self.wram.iter_mut().for_each(|b| *b = 0);
        Ok(())
    }

    fn reset(&mut self) {}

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

    fn lorom() -> Vec<u8> {
        let mut rom = vec![0u8; 0x8000];
        rom[0x7FC0..0x7FC5].copy_from_slice(b"TESTS");
        rom[0x7FDC] = 0x34;
        rom[0x7FDD] = 0x12;
        rom[0x7FDE] = 0xCB;
        rom[0x7FDF] = 0xED;
        rom
    }

    #[test]
    fn loads_lorom() {
        let mut snes = Snes::new();
        assert!(snes.load_rom(&lorom()).is_ok());
        assert_eq!(snes.name(), "SNES");
        assert_eq!(snes.frame().pixels.len(), SCREEN_W * SCREEN_H * 4);
    }

    #[test]
    fn rejects_bad_rom() {
        let mut snes = Snes::new();
        assert!(snes.load_rom(&[0u8; 16]).is_err());
    }
}
