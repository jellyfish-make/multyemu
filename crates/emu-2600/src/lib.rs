//! Atari 2600 module (base).
//!
//! Today: ROM bank-scheme detection (2K/4K/F8/F6/F4), TIA and RIOT stubs,
//! and the 6507 register model (a 6502 with 13 address lines — the core
//! from `emu-nes` is the reference for the instruction set). Nothing
//! executes yet — see `docs/ROADMAP.md` (6507 core → TIA kernel timing →
//! sound → controllers).

pub mod cart;
pub mod chips;

use cart::Cartridge;
use chips::{Riot, Tia};
use emu_core::{Emulator, Frame, InputState};

pub const SCREEN_W: usize = 160;
pub const SCREEN_H: usize = 192;

pub struct Atari2600 {
    cart: Option<Cartridge>,
    tia: Tia,
    riot: Riot,
    frame: Frame,
}

impl Atari2600 {
    pub fn new() -> Self {
        let mut frame = Frame::new(SCREEN_W as u32, SCREEN_H as u32);
        for px in frame.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[24, 24, 48, 0xFF]);
        }
        Self {
            cart: None,
            tia: Tia::new(),
            riot: Riot::new(),
            frame,
        }
    }
}

impl Default for Atari2600 {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for Atari2600 {
    fn name(&self) -> &'static str {
        "Atari 2600"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        let cart = Cartridge::from_bytes(rom).map_err(|e| e.to_string())?;
        self.cart = Some(cart);
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        self.tia.reset();
        self.riot.reset();
    }

    fn run_frame(&mut self) {}

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn audio_samples(&self) -> &[f32] {
        &[]
    }

    fn set_input(&mut self, _player: usize, pad: &InputState) {
        // Joystick: directions live in SWCHA, the fire button in INPT4/5.
        let mut swcha = 0xFF;
        if pad.up { swcha &= !0x10; }
        if pad.down { swcha &= !0x20; }
        if pad.left { swcha &= !0x40; }
        if pad.right { swcha &= !0x80; }
        self.riot.swcha = swcha;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cart::Scheme;

    #[test]
    fn loads_rom_and_resets_chips() {
        let mut a = Atari2600::new();
        assert!(a.load_rom(&vec![0; 4096]).is_ok());
        assert_eq!(a.name(), "Atari 2600");
        assert_eq!(a.cart.as_ref().unwrap().scheme, Scheme::K4);
        assert_eq!(a.frame().pixels.len(), SCREEN_W * SCREEN_H * 4);
    }

    #[test]
    fn joystick_updates_swcha() {
        let mut a = Atari2600::new();
        a.set_input(0, &InputState { up: true, a: true, ..Default::default() });
        assert_eq!(a.riot.swcha & 0x10, 0);
        assert_eq!(a.riot.swcha & 0x20, 0x20);
    }

    #[test]
    fn rejects_unknown_rom_size() {
        let mut a = Atari2600::new();
        assert!(a.load_rom(&vec![0; 100]).is_err());
    }
}
