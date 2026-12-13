//! Nintendo Entertainment System module.
//!
//! Wires together CPU, PPU, APU, RAM, controllers and the cartridge into the
//! [`emu_core::Emulator`] contract.

pub mod apu;
pub mod cart;
pub mod cpu;
pub mod input;
pub mod ppu;

use cart::Cartridge;
use cpu::{Bus, Cpu};
use emu_core::{Emulator, Frame, InputState};
use input::Controller;
use ppu::{Ppu, SCREEN_H, SCREEN_W};

/// ~29780.5 CPU cycles per NTSC frame.
const CYCLES_PER_FRAME: u64 = 29781;

pub struct Nes {
    cpu: Cpu,
    ppu: Ppu,
    apu: apu::Apu,
    ram: Vec<u8>,
    controllers: [Controller; 2],
    cart: Option<Cartridge>,
    frame: Frame,
}

/// Everything the CPU bus needs, destructured from [`Nes`] so `Cpu::step`
/// and the bus can be borrowed at the same time.
struct CpuBus<'a> {
    ram: &'a mut Vec<u8>,
    ppu: &'a mut Ppu,
    apu: &'a mut apu::Apu,
    controllers: &'a mut [Controller; 2],
    cart: &'a mut Option<Cartridge>,
    dma_page: Option<u8>,
}

impl CpuBus<'_> {
    fn ppu_reg(&mut self, addr: u16) -> u16 {
        0x2000 | (addr & 0x7)
    }
}

impl Bus for CpuBus<'_> {
    fn read(&mut self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x1FFF => self.ram[(addr & 0x07FF) as usize],
            0x2000..=0x3FFF => {
                let reg = self.ppu_reg(addr);
                let cart = self.cart.as_ref().unwrap();
                self.ppu.read_reg(reg, cart)
            }
            0x4015 => self.apu.read_status(),
            0x4016 => self.controllers[0].read(),
            0x4017 => self.controllers[1].read(),
            0x4000..=0x401F => 0,
            0x4020..=0xFFFF => self.cart.as_ref().unwrap().read_cpu(addr),
        }
    }

    fn write(&mut self, addr: u16, val: u8) {
        match addr {
            0x0000..=0x1FFF => self.ram[(addr & 0x07FF) as usize] = val,
            0x2000..=0x3FFF => {
                let reg = self.ppu_reg(addr);
                let cart = self.cart.as_mut().unwrap();
                self.ppu.write_reg(reg, val, cart);
            }
            0x4014 => {
                let base = (val as u16) << 8;
                let mut data = [0u8; 256];
                for (i, b) in data.iter_mut().enumerate() {
                    *b = Bus::read(self, base + i as u16);
                }
                let start = self.ppu.oam_addr_value();
                self.ppu.load_oam(start, &data);
                self.dma_page = Some(val);
            }
            0x4016 => {
                self.controllers[0].write_strobe(val);
                self.controllers[1].write_strobe(val);
            }
            0x4017 => self.controllers[1].write_strobe(val),
            0x4000..=0x401F => self.apu.write(addr, val),
            0x4020..=0xFFFF => self.cart.as_mut().unwrap().write_cpu(addr, val),
        }
    }
}

impl Nes {
    pub fn new() -> Self {
        Self {
            cpu: Cpu::new(),
            ppu: Ppu::new(),
            apu: apu::Apu::new(),
            ram: vec![0; 2048],
            controllers: [Controller::default(), Controller::default()],
            cart: None,
            frame: Frame::new(SCREEN_W as u32, SCREEN_H as u32),
        }
    }
}

impl Default for Nes {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for Nes {
    fn name(&self) -> &'static str {
        "NES"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        let cart = Cartridge::from_ines(rom).map_err(|e| e.to_string())?;
        self.cart = Some(cart);
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        self.ram.iter_mut().for_each(|b| *b = 0);
        self.ppu.reset();
        self.apu.reset();
        self.controllers
            .iter_mut()
            .for_each(|c| *c = Controller::default());
        if let Some(c) = self.cart.as_mut() {
            c.reset_banks();
        }
        let Nes { cpu, ram, ppu, apu, controllers, cart, .. } = self;
        let mut bus = CpuBus {
            ram,
            ppu,
            apu,
            controllers,
            cart,
            dma_page: None,
        };
        cpu.reset(&mut bus);
    }

    fn run_frame(&mut self) {
        if self.cart.is_none() {
            return;
        }

        // Render the PPU frame first so the CPU sees vblank / NMI for it.
        let Nes { ppu, cart, frame, .. } = self;
        if let Some(c) = cart.as_ref() {
            ppu.run_frame(c, &mut frame.pixels);
        }

        let mut executed = 0u64;
        while executed < CYCLES_PER_FRAME {
            let Nes { cpu, ram, ppu, apu, controllers, cart, .. } = self;
            let nmi = ppu.take_nmi();
            let mut bus = CpuBus {
                ram,
                ppu,
                apu,
                controllers,
                cart,
                dma_page: None,
            };
            if nmi {
                cpu.nmi(&mut bus);
            }
            let cycles = cpu.step(&mut bus);
            let dma = bus.dma_page.is_some();
            executed += cycles as u64 + if dma { 513 } else { 0 };
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn audio_samples(&self) -> &[f32] {
        &[]
    }

    fn set_input(&mut self, player: usize, pad: &InputState) {
        if player < 2 {
            self.controllers[player].set_state(pad);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal iNES image: 16KB PRG + 8KB CHR, NROM.
    fn test_rom() -> Vec<u8> {
        let mut rom = vec![0u8; 16 + 16384 + 8192];
        rom[0..4].copy_from_slice(b"NES\x1a");
        rom[4] = 1;
        rom[5] = 1;
        // Infinite loop at $8000
        rom[16] = 0xEA; // NOP
        rom[17] = 0x4C; // JMP $8000
        rom[18] = 0x00;
        rom[19] = 0x80;
        // Reset vector -> $8000 (PRG offset 0x3FFC in the 16KB bank)
        rom[16 + 16384 - 4] = 0x00;
        rom[16 + 16384 - 3] = 0x80;
        rom
    }

    #[test]
    fn loads_rom_and_runs_frames() {
        let mut nes = Nes::new();
        assert!(nes.load_rom(&test_rom()).is_ok());
        for _ in 0..10 {
            nes.run_frame();
        }
        assert_eq!(nes.frame().pixels.len(), 256 * 240 * 4);
        assert_eq!(nes.name(), "NES");
    }

    #[test]
    fn rejects_unsupported_mapper() {
        let mut rom = test_rom();
        rom[6] |= 0x40; // mapper 4 (MMC3), not supported yet
        let mut nes = Nes::new();
        assert!(nes.load_rom(&rom).is_err());
    }

    #[test]
    fn rejects_empty_rom() {
        let mut nes = Nes::new();
        assert!(nes.load_rom(&[]).is_err());
    }

    #[test]
    fn cpu_executes_program() {
        // Write #$42 to $0010, then loop forever.
        let mut rom = test_rom();
        rom[16] = 0xA9; // LDA #$42
        rom[17] = 0x42;
        rom[18] = 0x85; // STA $10
        rom[19] = 0x10;
        rom[20] = 0x4C; // JMP $8004 (loop on itself)
        rom[21] = 0x04;
        rom[22] = 0x80;
        let mut nes = Nes::new();
        nes.load_rom(&rom).unwrap();
        nes.run_frame();
        let Nes { ram, .. } = &mut nes;
        assert_eq!(ram[0x10], 0x42);
    }
}
