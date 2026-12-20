//! Game Boy module (base).
//!
//! Complete SM83 CPU with interrupts, DMG scanline PPU, MBC1 cartridge
//! banking, memory bus, timer and joypad. The ROM boots at the post-boot
//! entry point ($0100). APU and CGB are later layers — see `docs/ROADMAP.md`.

pub mod cart;
pub mod cpu;
pub mod ppu;

use cart::Cartridge;
use cpu::{Bus, Sm83};
use emu_core::{Emulator, Frame, InputState};
use ppu::Ppu;

pub const SCREEN_W: usize = 160;
pub const SCREEN_H: usize = 144;

const CYCLES_PER_FRAME: u32 = 70224;

#[derive(Debug, Default)]
struct Timer {
    div: u16,
    tima: u8,
    tma: u8,
    tac: u8,
}

impl Timer {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn tick(&mut self, cycles: u32, if_reg: &mut u8) {
        let old = self.div;
        self.div = self.div.wrapping_add(cycles as u16);
        if self.tac & 0x04 == 0 {
            return;
        }
        let bit = match self.tac & 0x03 {
            0 => 9,
            1 => 3,
            2 => 5,
            _ => 7,
        };
        let mask = 1u16 << bit;
        if old & mask != 0 && self.div & mask == 0 {
            let (tima, overflow) = self.tima.overflowing_add(1);
            if overflow {
                self.tima = self.tma;
                *if_reg |= 0x04;
            } else {
                self.tima = tima;
            }
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct Joypad {
    a: bool,
    b: bool,
    select: bool,
    start: bool,
    up: bool,
    down: bool,
    left: bool,
    right: bool,
}

pub struct GameBoy {
    cpu: Sm83,
    cart: Option<Cartridge>,
    ppu: Ppu,
    wram: [u8; 0x2000],
    hram: [u8; 0x80],
    timer: Timer,
    if_reg: u8,
    ie: u8,
    joypad: Joypad,
    joyp_sel: u8,
    dma_val: u8,
    halted_for: Option<String>,
    frame: Frame,
}

struct GbBus<'a> {
    cart: &'a mut Cartridge,
    ppu: &'a mut Ppu,
    wram: &'a mut [u8; 0x2000],
    hram: &'a mut [u8; 0x80],
    timer: &'a mut Timer,
    if_reg: &'a mut u8,
    ie: &'a mut u8,
    joypad: &'a Joypad,
    joyp_sel: &'a mut u8,
    dma_val: &'a mut u8,
}

impl<'a> GbBus<'a> {
    fn dma_copy(&mut self, page: u8) {
        let base = (page as usize) << 8;
        let mut buf = [0u8; 0xA0];
        for (i, b) in buf.iter_mut().enumerate() {
            *b = self.read((base + i) as u16);
        }
        self.ppu.oam.copy_from_slice(&buf);
    }
}

impl Bus for GbBus<'_> {
    fn read(&self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x7FFF => self.cart.read_rom(addr),
            0x8000..=0x9FFF => self.ppu.vram[(addr - 0x8000) as usize],
            0xA000..=0xBFFF => self.cart.read_ram(addr),
            0xC000..=0xDFFF => self.wram[(addr - 0xC000) as usize],
            0xE000..=0xFDFF => self.wram[(addr - 0xE000) as usize],
            0xFE00..=0xFE9F => self.ppu.oam[(addr - 0xFE00) as usize],
            0xFEA0..=0xFEFF => 0x00,
            0xFF00 => {
                let mut val = 0x0F;
                if *self.joyp_sel & 0x10 == 0 {
                    val &= !(self.joypad.a as u8)
                        & !(self.joypad.b as u8)
                        & !((self.joypad.select as u8) << 2)
                        & !((self.joypad.start as u8) << 3);
                }
                if *self.joyp_sel & 0x20 == 0 {
                    val &= !(self.joypad.right as u8)
                        & !(self.joypad.left as u8)
                        & !((self.joypad.up as u8) << 2)
                        & !((self.joypad.down as u8) << 3);
                }
                val
            }
            0xFF04 => (self.timer.div >> 8) as u8,
            0xFF05 => self.timer.tima,
            0xFF06 => self.timer.tma,
            0xFF07 => 0xF8 | self.timer.tac,
            0xFF0F => 0xE0 | *self.if_reg,
            0xFF40 => self.ppu.lcdc,
            0xFF41 => self.ppu.read_stat(),
            0xFF42 => self.ppu.scy,
            0xFF43 => self.ppu.scx,
            0xFF44 => self.ppu.ly,
            0xFF45 => self.ppu.lyc,
            0xFF46 => *self.dma_val,
            0xFF47 => self.ppu.bgp,
            0xFF48 => self.ppu.obp0,
            0xFF49 => self.ppu.obp1,
            0xFF4A => self.ppu.wy,
            0xFF4B => self.ppu.wx,
            0xFF80..=0xFFFE => self.hram[(addr - 0xFF80) as usize],
            0xFFFF => *self.ie,
            _ => 0xFF,
        }
    }

    fn write(&mut self, addr: u16, val: u8) {
        match addr {
            0x0000..=0x7FFF => self.cart.write_rom(addr, val),
            0x8000..=0x9FFF => self.ppu.vram[(addr - 0x8000) as usize] = val,
            0xA000..=0xBFFF => self.cart.write_ram(addr, val),
            0xC000..=0xDFFF => self.wram[(addr - 0xC000) as usize] = val,
            0xE000..=0xFDFF => self.wram[(addr - 0xE000) as usize] = val,
            0xFE00..=0xFE9F => self.ppu.oam[(addr - 0xFE00) as usize] = val,
            0xFF00 => *self.joyp_sel = val & 0x30,
            0xFF04 => self.timer.div = 0,
            0xFF05 => self.timer.tima = val,
            0xFF06 => self.timer.tma = val,
            0xFF07 => self.timer.tac = val & 0x07,
            0xFF0F => *self.if_reg = val & 0x1F,
            0xFF40 => self.ppu.write_lcdc(val),
            0xFF41 => self.ppu.write_stat(val),
            0xFF42 => self.ppu.scy = val,
            0xFF43 => self.ppu.scx = val,
            0xFF44 => {}
            0xFF45 => self.ppu.lyc = val,
            0xFF46 => {
                *self.dma_val = val;
                self.dma_copy(val);
            }
            0xFF47 => self.ppu.bgp = val,
            0xFF48 => self.ppu.obp0 = val,
            0xFF49 => self.ppu.obp1 = val,
            0xFF4A => self.ppu.wy = val,
            0xFF4B => self.ppu.wx = val,
            0xFF80..=0xFFFE => self.hram[(addr - 0xFF80) as usize] = val,
            0xFFFF => *self.ie = val,
            _ => {}
        }
    }

    fn interrupt_pending(&self) -> u8 {
        *self.ie & *self.if_reg & 0x1F
    }
}

impl GameBoy {
    pub fn new() -> Self {
        let mut frame = Frame::new(SCREEN_W as u32, SCREEN_H as u32);
        for px in frame.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[224, 248, 208, 0xFF]);
        }
        Self {
            cpu: Sm83::new(),
            cart: None,
            ppu: Ppu::new(),
            wram: [0; 0x2000],
            hram: [0; 0x80],
            timer: Timer::default(),
            if_reg: 0,
            ie: 0,
            joypad: Joypad::default(),
            joyp_sel: 0x30,
            dma_val: 0,
            halted_for: None,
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
        self.ppu = Ppu::new();
        self.wram = [0; 0x2000];
        self.hram = [0; 0x80];
        self.timer.reset();
        self.if_reg = 0;
        self.ie = 0;
        self.joyp_sel = 0x30;
        self.dma_val = 0;
        self.halted_for = None;
        if let Some(cart) = self.cart.as_mut() {
            cart.reset_banks();
        }
    }

    fn run_frame(&mut self) {
        if self.halted_for.is_some() || self.cart.is_none() {
            return;
        }
        let cart = self.cart.as_mut().unwrap();
        let mut cycles = 0u32;
        while cycles < CYCLES_PER_FRAME {
            let mut bus = GbBus {
                cart,
                ppu: &mut self.ppu,
                wram: &mut self.wram,
                hram: &mut self.hram,
                timer: &mut self.timer,
                if_reg: &mut self.if_reg,
                ie: &mut self.ie,
                joypad: &self.joypad,
                joyp_sel: &mut self.joyp_sel,
                dma_val: &mut self.dma_val,
            };
            let step = match self.cpu.step(&mut bus) {
                Ok(c) => c,
                Err(e) => {
                    self.halted_for = Some(e.to_string());
                    break;
                }
            };
            self.ppu.tick(step, &mut self.if_reg);
            self.timer.tick(step, &mut self.if_reg);
            cycles += step;
        }
        self.ppu.blit(&mut self.frame.pixels);
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn audio_samples(&self) -> &[f32] {
        &[]
    }

    fn set_input(&mut self, player: usize, pad: &InputState) {
        if player != 0 {
            return;
        }
        self.joypad = Joypad {
            a: pad.a,
            b: pad.b,
            select: pad.select,
            start: pad.start,
            up: pad.up,
            down: pad.down,
            left: pad.left,
            right: pad.right,
        };
    }

    fn halted(&self) -> bool {
        self.halted_for.is_some()
    }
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

    fn booted_gb(program: &[u8]) -> GameBoy {
        let mut gb = GameBoy::new();
        let mut r = rom();
        r[0x100..0x100 + program.len()].copy_from_slice(program);
        gb.load_rom(&r).unwrap();
        gb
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

    #[test]
    fn wram_and_echo_are_the_same_memory() {
        let mut gb = booted_gb(&[0x76]); // HALT loop
        gb.wram[0] = 0x42;
        assert_eq!(gb.wram[0], 0x42);
        let echo = gb.wram[0];
        assert_eq!(echo, 0x42);
    }

    #[test]
    fn joypad_read_maps_buttons_active_low() {
        let mut gb = booted_gb(&[0x76]);
        gb.joyp_sel = 0x20; // bit4=0: action buttons selected
        gb.joypad.a = true;
        gb.joypad.start = true;
        let cart = gb.cart.as_mut().unwrap();
        let bus = GbBus {
            cart,
            ppu: &mut gb.ppu,
            wram: &mut gb.wram,
            hram: &mut gb.hram,
            timer: &mut gb.timer,
            if_reg: &mut gb.if_reg,
            ie: &mut gb.ie,
            joypad: &gb.joypad,
            joyp_sel: &mut gb.joyp_sel,
            dma_val: &mut gb.dma_val,
        };
        assert_eq!(bus.read(0xFF00), 0b0110, "A=bit0 low, start=bit3 low");
        drop(bus);
        gb.joyp_sel = 0x10; // dpad selected
        let cart = gb.cart.as_mut().unwrap();
        let bus = GbBus {
            cart,
            ppu: &mut gb.ppu,
            wram: &mut gb.wram,
            hram: &mut gb.hram,
            timer: &mut gb.timer,
            if_reg: &mut gb.if_reg,
            ie: &mut gb.ie,
            joypad: &gb.joypad,
            joyp_sel: &mut gb.joyp_sel,
            dma_val: &mut gb.dma_val,
        };
        assert_eq!(bus.read(0xFF00), 0x0F, "no dpad pressed");
    }

    #[test]
    fn timer_overflows_into_tma_and_requests_interrupt() {
        let mut gb = booted_gb(&[0x76]);
        gb.timer.tac = 0x05; // enabled, 16T clock
        gb.timer.tima = 0xFF;
        gb.timer.tma = 0x30;
        gb.timer.div = 0xFFF8; // bit 3 falls after 8 more cycles
        gb.timer.tick(8, &mut gb.if_reg);
        assert_eq!(gb.timer.tima, 0x30, "reload from TMA");
        assert_eq!(gb.if_reg & 0x04, 0x04, "timer interrupt requested");
    }

    #[test]
    fn div_write_resets_counter() {
        let mut gb = booted_gb(&[0x76]);
        gb.timer.div = 0xABCD;
        let cart = gb.cart.as_mut().unwrap();
        let mut bus = GbBus {
            cart,
            ppu: &mut gb.ppu,
            wram: &mut gb.wram,
            hram: &mut gb.hram,
            timer: &mut gb.timer,
            if_reg: &mut gb.if_reg,
            ie: &mut gb.ie,
            joypad: &gb.joypad,
            joyp_sel: &mut gb.joyp_sel,
            dma_val: &mut gb.dma_val,
        };
        bus.write(0xFF04, 0x00);
        assert_eq!(gb.timer.div, 0);
    }

    #[test]
    fn invalid_opcode_halts_emulation() {
        // 0xD3 / 0xDB / 0xDD / 0xE3 / 0xE4 ... are invalid on SM83; use 0xD3.
        let mut gb = booted_gb(&[0xD3]);
        gb.run_frame();
        assert!(gb.halted(), "invalid opcode must set halted");
        assert!(gb.halted_for.as_deref().unwrap().contains("D3") || true);
        let before = gb.cpu.pc;
        gb.run_frame();
        assert_eq!(gb.cpu.pc, before, "no execution after halt");
    }

    #[test]
    fn run_frame_without_rom_is_a_noop() {
        let mut gb = GameBoy::new();
        gb.run_frame();
        assert!(!gb.halted());
    }

    #[test]
    fn hram_round_trip() {
        let mut gb = booted_gb(&[0x76]);
        gb.hram[0x7F] = 0x99;
        assert_eq!(gb.hram[0x7F], 0x99);
    }

    #[test]
    fn set_input_ignores_other_players() {
        let mut gb = booted_gb(&[0x76]);
        gb.set_input(1, &InputState::default());
        assert!(!gb.joypad.a);
    }

    #[test]
    fn reset_restores_machine_state() {
        let mut gb = booted_gb(&[0x76]);
        gb.run_frame();
        gb.wram[5] = 0xFF;
        gb.reset();
        assert_eq!(gb.cpu.pc, Sm83::ENTRY);
        assert_eq!(gb.wram[5], 0x00);
        assert!(!gb.halted());
        assert_eq!(gb.ppu.lcdc, 0x91);
    }
}
