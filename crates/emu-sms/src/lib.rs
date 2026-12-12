//! Sega Master System / Game Gear module (base).
//!
//! Two machines share one core: the SMS (256×192) and the Game Gear
//! (160×144). Today: optional "TMR SEGA" header parsing and the Z80
//! register model. Nothing executes yet — see `docs/ROADMAP.md`
//! (Z80 core → VDP → PSG/SN76489).

pub mod cpu;
pub mod rom;

use cpu::Z80;
use emu_core::{Emulator, Frame, InputState};
use rom::RomInfo;

pub const SMS_W: usize = 256;
pub const SMS_H: usize = 192;
pub const GG_W: usize = 160;
pub const GG_H: usize = 144;

fn placeholder_frame(w: usize, h: usize) -> Frame {
    let mut frame = Frame::new(w as u32, h as u32);
    for px in frame.pixels.chunks_exact_mut(4) {
        px.copy_from_slice(&[24, 24, 48, 0xFF]);
    }
    frame
}

/// Shared core of both machines.
struct SmsCore {
    cpu: Z80,
    info: Option<RomInfo>,
}

pub struct Sms {
    core: SmsCore,
    frame: Frame,
}

pub struct GameGear {
    core: SmsCore,
    frame: Frame,
}

impl Sms {
    pub fn new() -> Self {
        Self {
            core: SmsCore { cpu: Z80::new(), info: None },
            frame: placeholder_frame(SMS_W, SMS_H),
        }
    }
}

impl Default for Sms {
    fn default() -> Self {
        Self::new()
    }
}

impl GameGear {
    pub fn new() -> Self {
        Self {
            core: SmsCore { cpu: Z80::new(), info: None },
            frame: placeholder_frame(GG_W, GG_H),
        }
    }
}

impl Default for GameGear {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for Sms {
    fn name(&self) -> &'static str {
        "Master System"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        self.core.info = RomInfo::from_bytes(rom);
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        self.core.cpu.reset();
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

impl Emulator for GameGear {
    fn name(&self) -> &'static str {
        "Game Gear"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        self.core.info = RomInfo::from_bytes(rom);
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        self.core.cpu.reset();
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
        rom[0x7FF0..0x7FF8].copy_from_slice(b"TMR SEGA");
        rom[0x7FFF] = b'J';
        rom
    }

    #[test]
    fn sms_loads_and_boots() {
        let mut sms = Sms::new();
        assert!(sms.load_rom(&rom()).is_ok());
        assert_eq!(sms.name(), "Master System");
        assert_eq!(sms.core.cpu.pc, Z80::ENTRY);
        assert_eq!(sms.core.info.as_ref().unwrap().region, 'J');
        assert_eq!(sms.frame().pixels.len(), SMS_W * SMS_H * 4);
    }

    #[test]
    fn gg_loads_with_smaller_frame() {
        let mut gg = GameGear::new();
        assert!(gg.load_rom(&rom()).is_ok());
        assert_eq!(gg.name(), "Game Gear");
        assert_eq!(gg.frame().pixels.len(), GG_W * GG_H * 4);
    }

    #[test]
    fn headerless_rom_still_loads() {
        let mut sms = Sms::new();
        assert!(sms.load_rom(&vec![0u8; 0x1000]).is_ok());
        assert!(sms.core.info.is_none());
    }
}
