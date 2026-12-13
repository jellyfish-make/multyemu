//! Super Nintendo module (base).
//!
//! Today: ROM detection (LoROM / HiROM, checksum-validated), the 65816
//! emulation-mode subset (LDA/STA, INX/DEX, JMP, BRA) and a light
//! compatibility layer: WRAM + ROM mapped on the CPU bus, reset vector read
//! from the real header, and a few thousand instructions executed per frame
//! until the first unimplemented opcode (then `halted()` reports it).
//! See `docs/ROADMAP.md` for the intended layer order (wider 65816 core,
//! PPU modes 0-7, APU/DSP, DMA).

pub mod cart;
pub mod cpu;

use cart::{Cartridge, RomMap};
use cpu::Wdc65816;
use emu_core::{Emulator, Frame, InputState};

pub const SCREEN_W: usize = 256;
pub const SCREEN_H: usize = 224;

/// WRAM is $7E0000-$7FFFFF (128 KB); banks 0-3F mirror the first 8 KB.
const WRAM_BASE: u32 = 0x7E_0000;

pub struct Snes {
    cart: Option<Cartridge>,
    cpu: Wdc65816,
    wram: Vec<u8>,
    cpu_halted: bool,
    frame: Frame,
}

/// The slices the CPU bus needs, destructured from [`Snes`].
struct SnesBus<'a> {
    rom: &'a [u8],
    map: RomMap,
    wram: &'a mut [u8],
}

impl cpu::Bus for SnesBus<'_> {
    fn read8(&mut self, addr: u32) -> u8 {
        let bank = addr >> 16;
        let a = addr & 0xFFFF;
        if bank >= 0x7E {
            let off = (addr - WRAM_BASE) as usize & 0x1FFFF;
            return self.wram[off];
        }
        if bank < 0x40 && a < 0x2000 {
            return self.wram[a as usize];
        }
        let rom_offset = match self.map {
            RomMap::Lorom if a >= 0x8000 && bank != 0x7E => {
                ((bank as usize >> 1) << 15) | (a as usize & 0x7FFF)
            }
            RomMap::Hirom if (0x40..=0xFF).contains(&bank) => {
                ((bank as usize) << 16) | (a as usize & 0x7FFF)
            }
            _ => return 0,
        };
        self.rom.get(rom_offset).copied().unwrap_or(0)
    }

    fn write8(&mut self, addr: u32, val: u8) {
        let bank = addr >> 16;
        let a = addr & 0xFFFF;
        if bank >= 0x7E {
            let off = (addr - WRAM_BASE) as usize & 0x1FFFF;
            self.wram[off] = val;
        } else if bank < 0x40 && a < 0x2000 {
            self.wram[a as usize] = val;
        }
    }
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
            cpu_halted: false,
            frame,
        }
    }

    /// CPU register model (drives the light execution layer).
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
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        self.wram.iter_mut().for_each(|b| *b = 0);
        self.cpu_halted = false;
        self.cpu = Wdc65816::new();
        if let Some(cart) = &self.cart {
            // The reset vector lives at the end of the ROM: $7FFC (LoROM)
            // or $FFFC (HiROM).
            let v = match cart.map {
                RomMap::Lorom => {
                    u16::from_le_bytes([cart.rom[0x7FFC], cart.rom[0x7FFD]])
                }
                RomMap::Hirom => {
                    u16::from_le_bytes([cart.rom[0xFFFC], cart.rom[0xFFFD]])
                }
            };
            self.cpu.pc = v;
        }
    }

    fn run_frame(&mut self) {
        if self.cart.is_none() || self.cpu_halted {
            return;
        }
        // Light layer: a few thousand instructions per frame; the budget
        // grows when the 65816 core does.
        for _ in 0..20_000 {
            let Snes { cpu, cart, wram, cpu_halted, .. } = self;
            let Some(c) = cart.as_ref() else { return };
            let mut bus = SnesBus {
                rom: &c.rom,
                map: c.map,
                wram,
            };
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
    use cpu::Bus;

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

    #[test]
    fn reset_reads_vector_from_header() {
        let mut rom = lorom();
        rom[0x7FFC] = 0x00;
        rom[0x7FFD] = 0x80;
        let mut snes = Snes::new();
        snes.load_rom(&rom).unwrap();
        snes.reset();
        assert_eq!(snes.cpu.pc, 0x8000);
    }

    #[test]
    fn executes_until_unimplemented_then_halt() {
        let mut rom = lorom();
        rom[0x7FFC] = 0x00;
        rom[0x7FFD] = 0x80;
        // $00:8000 maps to file offset $0000 in LoROM: LDA #$42, BRK
        rom[0x0000] = 0xA9;
        rom[0x0001] = 0x42;
        rom[0x0002] = 0x00;
        let mut snes = Snes::new();
        snes.load_rom(&rom).unwrap();
        snes.run_frame();
        assert_eq!(snes.cpu.a, 0x42);
        assert!(snes.halted());
        // A second frame does nothing: the machine stays halted.
        snes.run_frame();
        assert!(snes.halted());
    }

    #[test]
    fn wram_and_rom_through_bus() {
        let mut snes = Snes::new();
        snes.load_rom(&lorom()).unwrap();
        let Snes { cart, wram, .. } = &mut snes;
        let c = cart.as_ref().unwrap();
        let mut bus = SnesBus {
            rom: &c.rom,
            map: c.map,
            wram: wram.as_mut_slice(),
        };
        bus.write8(0x7E_0020, 0x37);
        assert_eq!(bus.read8(0x7E_0020), 0x37);
        // The first 8 KB of banks 0-3F mirror WRAM.
        assert_eq!(bus.read8(0x000020), 0x37);
        bus.write8(0x000010, 0x5A);
        assert_eq!(bus.read8(0x7E_0010), 0x5A);
        // LoROM mapping: $00FFC0 reads the header title.
        assert_eq!(bus.read8(0x00FFC0), b'T');
        // Outside ROM/WRAM ranges: open bus.
        assert_eq!(bus.read8(0x004000), 0);
    }
}
