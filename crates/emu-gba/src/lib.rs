//! Game Boy Advance module (foundation).
//!
//! What exists today:
//! - cartridge header parsing with checksum validation (`cart`)
//! - the full GBA memory ranges as plain buffers and a ROM bus (`GbaBus`)
//! - an ARM7TDMI register file that executes branch instructions and
//!   halts on the first unimplemented instruction (`cpu`)
//!
//! What is missing (see `docs/ROADMAP.md`): the rest of the ARM7TDMI +
//! Thumb instruction sets, the BIOS boot sequence (we jump straight to the
//! ROM entry point at $08000000), PPU, APU, timers, DMA and interrupts.

pub mod cart;
pub mod cpu;

use cart::Cartridge;
use cpu::{Arm7TDMI, Step};
use emu_core::{Emulator, Frame, InputState};

pub const SCREEN_W: usize = 240;
pub const SCREEN_H: usize = 160;

/// ROM starts here on the GBA bus.
const ROM_BASE: u32 = 0x0800_0000;

pub struct Gba {
    cpu: Arm7TDMI,
    cart: Option<Cartridge>,
    ewram: Vec<u8>,
    iwram: Vec<u8>,
    vram: Vec<u8>,
    cpu_halted: bool,
    frame: Frame,
}

/// The slices the CPU bus needs, destructured from [`Gba`].
struct GbaBus<'a> {
    rom: &'a [u8],
    ewram: &'a mut Vec<u8>,
    iwram: &'a mut Vec<u8>,
    vram: &'a mut Vec<u8>,
}

impl cpu::Bus for GbaBus<'_> {
    fn read32(&mut self, addr: u32) -> u32 {
        match addr {
            ROM_BASE..=0x08FF_FFFF => {
                let off = (addr - ROM_BASE) as usize % self.rom.len().max(1);
                let b = |i: usize| *self.rom.get(off + i).unwrap_or(&0) as u32;
                b(0) | b(1) << 8 | b(2) << 16 | b(3) << 24
            }
            0x0200_0000..=0x0203_FFFF => {
                let off = ((addr - 0x0200_0000) & !3) as usize;
                u32::from_le_bytes(self.ewram[off..off + 4].try_into().unwrap())
            }
            0x0300_0000..=0x0300_7FFF => {
                let off = ((addr - 0x0300_0000) & !3) as usize;
                u32::from_le_bytes(self.iwram[off..off + 4].try_into().unwrap())
            }
            0x0600_0000..=0x0601_7FFF => {
                let off = ((addr - 0x0600_0000) & !3) as usize;
                u32::from_le_bytes(self.vram[off..off + 4].try_into().unwrap())
            }
            _ => 0,
        }
    }

    fn read8(&mut self, addr: u32) -> u8 {
        match addr {
            ROM_BASE..=0x08FF_FFFF => {
                let off = (addr - ROM_BASE) as usize % self.rom.len().max(1);
                *self.rom.get(off).unwrap_or(&0)
            }
            0x0200_0000..=0x0203_FFFF => self.ewram[(addr - 0x0200_0000) as usize],
            0x0300_0000..=0x0300_7FFF => self.iwram[(addr - 0x0300_0000) as usize],
            0x0600_0000..=0x0601_7FFF => self.vram[(addr - 0x0600_0000) as usize],
            _ => 0,
        }
    }

    fn write8(&mut self, addr: u32, val: u8) {
        match addr {
            0x0200_0000..=0x0203_FFFF => self.ewram[(addr - 0x0200_0000) as usize] = val,
            0x0300_0000..=0x0300_7FFF => self.iwram[(addr - 0x0300_0000) as usize] = val,
            0x0600_0000..=0x0601_7FFF => self.vram[(addr - 0x0600_0000) as usize] = val,
            _ => {}
        }
    }

    fn write32(&mut self, addr: u32, val: u32) {
        let bytes = val.to_le_bytes();
        match addr {
            0x0200_0000..=0x0203_FFFF => {
                let off = ((addr - 0x0200_0000) & !3) as usize;
                self.ewram[off..off + 4].copy_from_slice(&bytes);
            }
            0x0300_0000..=0x0300_7FFF => {
                let off = ((addr - 0x0300_0000) & !3) as usize;
                self.iwram[off..off + 4].copy_from_slice(&bytes);
            }
            0x0600_0000..=0x0601_7FFF => {
                let off = ((addr - 0x0600_0000) & !3) as usize;
                self.vram[off..off + 4].copy_from_slice(&bytes);
            }
            _ => {}
        }
    }
}

impl Gba {
    pub fn new() -> Self {
        let mut frame = Frame::new(SCREEN_W as u32, SCREEN_H as u32);
        for px in frame.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[24, 24, 48, 0xFF]);
        }
        Self {
            cpu: Arm7TDMI::new(),
            cart: None,
            cpu_halted: false,
            ewram: vec![0; 0x40000],
            iwram: vec![0; 0x8000],
            vram: vec![0; 0x18000],
            frame,
        }
    }
}

impl Default for Gba {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for Gba {
    fn name(&self) -> &'static str {
        "GBA"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        let cart = Cartridge::from_bytes(rom).map_err(|e| e.to_string())?;
        self.cart = Some(cart);
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        self.ewram.iter_mut().for_each(|b| *b = 0);
        self.iwram.iter_mut().for_each(|b| *b = 0);
        self.vram.iter_mut().for_each(|b| *b = 0);
        // The real console boots through the BIOS; until a BIOS is emulated
        // we start the CPU directly on the cartridge entry point.
        self.cpu.reset(ROM_BASE);
        self.cpu_halted = false;
    }

    fn run_frame(&mut self) {
        if self.cart.is_none() {
            return;
        }
        // ~16.78 MHz / 59.727 Hz, 4 bytes per instruction word fetch.
        let budget: u64 = 280_896 / 4;
        let mut executed = 0u64;
        while executed < budget {
            let Gba { cpu, cart, ewram, iwram, vram, .. } = self;
            let rom = &cart.as_ref().unwrap().rom;
            let mut bus = GbaBus { rom, ewram, iwram, vram };
            match cpu.step(&mut bus) {
                Step::Ran(c) => executed += c as u64,
                Step::Unimplemented => {
                    self.cpu_halted = true;
                    break;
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

    fn rom() -> Vec<u8> {
        let mut rom = vec![0u8; 1024];
        rom[0xA0..0xA4].copy_from_slice(b"TEST");
        let mut sum = 0u8;
        for &b in &rom[0xA0..0xBD] {
            sum = sum.wrapping_add(b);
        }
        rom[0xBD] = 0x19u8.wrapping_add(sum).wrapping_neg();
        rom
    }

    #[test]
    fn loads_rom() {
        let mut gba = Gba::new();
        assert!(gba.load_rom(&rom()).is_ok());
        assert_eq!(gba.name(), "GBA");
        gba.run_frame();
        assert_eq!(gba.frame().pixels.len(), SCREEN_W * SCREEN_H * 4);
    }

    #[test]
    fn rejects_bad_rom() {
        let mut gba = Gba::new();
        assert!(gba.load_rom(&[0u8; 8]).is_err());
    }

    #[test]
    fn runs_branch_from_rom() {
        let mut r = rom();
        // B +0 at the entry point: infinite loop at $08000000
        r[0..4].copy_from_slice(&0xEA00_0000u32.to_le_bytes());
        let mut gba = Gba::new();
        gba.load_rom(&r).unwrap();
        gba.run_frame();
        let Gba { cpu, .. } = &mut gba;
        assert_eq!(cpu.r[15], ROM_BASE + 8);
    }
}
