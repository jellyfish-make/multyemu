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
    cpu_halted: bool,
    frame: Frame,
}

/// The SH-4 bus of the light layer: the IP.BIN image copied at $8C008000,
/// like the BIOS does. Everything else is open bus for now.
struct DcBus<'a> {
    image: &'a [u8],
}

impl cpu::Bus for DcBus<'_> {
    fn read16(&mut self, addr: u32) -> u16 {
        let off = (addr - Sh4::BOOT_ENTRY) as usize;
        if addr >= Sh4::BOOT_ENTRY && off + 1 < self.image.len() {
            u16::from_le_bytes([self.image[off], self.image[off + 1]])
        } else {
            0
        }
    }

    fn read32(&mut self, addr: u32) -> u32 {
        let off = (addr - Sh4::BOOT_ENTRY) as usize;
        if addr >= Sh4::BOOT_ENTRY && off + 3 < self.image.len() {
            u32::from_le_bytes([
                self.image[off],
                self.image[off + 1],
                self.image[off + 2],
                self.image[off + 3],
            ])
        } else {
            0
        }
    }

    fn write32(&mut self, _addr: u32, _val: u32) {}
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
            cpu_halted: false,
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
        self.cpu_halted = false;
    }

    fn run_frame(&mut self) {
        if self.image.is_none() || self.cpu_halted {
            return;
        }
        // Light layer: a few thousand instructions per frame until the
        // first unimplemented one.
        for _ in 0..2_000 {
            let Dreamcast { cpu, image, cpu_halted, .. } = self;
            let Some(img) = image.as_ref() else { return };
            let mut bus = DcBus { image: img };
            match cpu.step(&mut bus) {
                cpu::Step::Ran(_) => {}
                cpu::Step::Unimplemented => {
                    *cpu_halted = true;
                    return;
                }
            }
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn audio_samples(&self) -> &[f32] {
        &[]
    }

    fn set_input(&mut self, _player: usize, _pad: &InputState) {}

    fn halted(&self) -> bool {
        self.cpu_halted
    }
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

    #[test]
    fn executes_ip_bin_until_unimplemented_then_halt() {
        let mut dc = Dreamcast::new();
        dc.load_rom(&image()).unwrap();
        let img = dc.image.as_mut().unwrap();
        img[0..2].copy_from_slice(&0xE0FFu16.to_le_bytes()); // MOV #-1, R0
        img[2..4].copy_from_slice(&0x0009u16.to_le_bytes()); // not implemented yet
        dc.reset();
        dc.run_frame();
        assert_eq!(dc.cpu.r[0], 0xFFFF_FFFF);
        assert!(dc.halted());
        dc.run_frame();
        assert!(dc.halted());
    }
}
