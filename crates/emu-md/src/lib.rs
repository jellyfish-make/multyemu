//! Sega Mega Drive / Genesis module (base).
//!
//! Today: ROM header parsing, the 68000 CPU base subset (MOVE/ADD/SUB/CMP/
//! Bcc/LEA/JMP/JSR families) with the memory map (ROM, 64 KB work RAM) and
//! a ~7670453 Hz / 60 Hz cycle budget. VDP, PSG/YM2612 and controller ports
//! are later layers — see `docs/ROADMAP.md`.

pub mod cpu;
pub mod rom;

use cpu::{Bus, MC68000};
use emu_core::{Emulator, Frame, InputState};
use rom::RomInfo;

pub const SCREEN_W: usize = 320;
pub const SCREEN_H: usize = 224;

const RAM_BASE: u32 = 0xFF0000;
const RAM_SIZE: usize = 0x10000;

pub struct MegaDrive {
    cpu: MC68000,
    rom: Option<Vec<u8>>,
    ram: Box<[u8; RAM_SIZE]>,
    info: Option<RomInfo>,
    pad: InputState,
    halted_for: Option<String>,
    frame: Frame,
}

struct MDBus<'a> {
    rom: &'a [u8],
    ram: &'a mut [u8; RAM_SIZE],
}

impl Bus for MDBus<'_> {
    fn read8(&self, addr: u32) -> u8 {
        match addr {
            0x000000..=0x3FFFFF => {
                let len = self.rom.len() as u32;
                if len == 0 {
                    return 0xFF;
                }
                self.rom[(addr % len) as usize]
            }
            RAM_BASE..=0xFFFFFF => self.ram[((addr - RAM_BASE) as usize) & (RAM_SIZE - 1)],
            _ => 0xFF,
        }
    }

    fn write8(&mut self, addr: u32, val: u8) {
        if let RAM_BASE..=0xFFFFFF = addr {
            self.ram[((addr - RAM_BASE) as usize) & (RAM_SIZE - 1)] = val;
        }
    }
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
            ram: Box::new([0; RAM_SIZE]),
            info: None,
            pad: InputState::default(),
            halted_for: None,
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
        *self.ram = [0; RAM_SIZE];
        self.halted_for = None;
    }

    fn run_frame(&mut self) {
        if self.halted_for.is_some() || self.rom.is_none() {
            return;
        }
        let rom = self.rom.as_ref().unwrap();
        let mut cycles = 0u32;
        while cycles < cpu::CYCLES_PER_FRAME {
            let mut bus = MDBus {
                rom,
                ram: &mut self.ram,
            };
            match self.cpu.step(&mut bus) {
                cpu::Step::Ran(c) => cycles += c,
                cpu::Step::Unimplemented => {
                    self.halted_for = Some(format!(
                        "istruzione 68000 non implementata a {:06X}",
                        self.cpu.pc.wrapping_sub(2)
                    ));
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

    fn set_input(&mut self, player: usize, pad: &InputState) {
        if player == 0 {
            self.pad = *pad;
        }
    }

    fn halted(&self) -> bool {
        self.halted_for.is_some()
    }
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

    fn rom_with(program: &[(u32, u16)]) -> Vec<u8> {
        let mut r = rom();
        for &(addr, word) in program {
            r[addr as usize..addr as usize + 2].copy_from_slice(&word.to_be_bytes());
        }
        r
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

    #[test]
    fn run_frame_executes_code_and_writes_ram() {
        // At $0400: move.l #$11223344,$FF0000.l ; then halt in a tight
        // branch-free loop is not available — use a self-jump.
        let md_rom = rom_with(&[
            (0x0400, 0x23FC), // move.l #$11223344,$FF0000.l
            (0x0402, 0x1122),
            (0x0404, 0x3344),
            (0x0406, 0x00FF),
            (0x0408, 0x0000),
            (0x040A, 0x60FE), // bra.s self
        ]);
        let mut md = MegaDrive::new();
        md.load_rom(&md_rom).unwrap();
        md.run_frame();
        let base = RAM_BASE as usize & (RAM_SIZE - 1);
        assert_eq!(
            u32::from_be_bytes(md.ram[base..base + 4].try_into().unwrap()),
            0x1122_3344
        );
        assert!(!md.halted());
    }

    #[test]
    fn unimplemented_opcode_halts() {
        let md_rom = rom_with(&[(0x0400, 0xE123)]);
        let mut md = MegaDrive::new();
        md.load_rom(&md_rom).unwrap();
        md.run_frame();
        assert!(md.halted());
        assert!(md.halted_for.as_deref().unwrap().contains("non implementata"));
    }

    #[test]
    fn run_frame_without_rom_is_a_noop() {
        let mut md = MegaDrive::new();
        md.run_frame();
        assert!(!md.halted());
    }

    #[test]
    fn reset_clears_ram_and_halt() {
        let md_rom = rom_with(&[(0x0400, 0xE123)]);
        let mut md = MegaDrive::new();
        md.load_rom(&md_rom).unwrap();
        md.run_frame();
        assert!(md.halted());
        md.reset();
        assert!(!md.halted());
        assert!(md.ram.iter().all(|&b| b == 0));
    }

    #[test]
    fn set_input_ignores_other_players() {
        let mut md = MegaDrive::new();
        md.set_input(1, &InputState::default());
        assert!(!md.pad.a);
    }
}
