//! Sega Master System / Game Gear module (base).
//!
//! Two machines share one core: the SMS (256×192) and the Game Gear
//! (160×144). Today: optional "TMR SEGA" header parsing, the complete Z80
//! core with the memory map (ROM with the Sega 16 KB mapper, 8 KB work
//! RAM), controller ports and a ~59659 cycle frame budget. VDP and
//! PSG/SN76489 are later layers — see `docs/ROADMAP.md`.

pub mod cpu;
pub mod rom;

use cpu::{Bus, Step, Z80};
use emu_core::{Emulator, Frame, InputState};

pub const SMS_W: usize = 256;
pub const SMS_H: usize = 192;
pub const GG_W: usize = 160;
pub const GG_H: usize = 144;

const RAM_SIZE: usize = 0x2000;

fn placeholder_frame(w: usize, h: usize) -> Frame {
    let mut frame = Frame::new(w as u32, h as u32);
    for px in frame.pixels.chunks_exact_mut(4) {
        px.copy_from_slice(&[24, 24, 48, 0xFF]);
    }
    frame
}

/// Sega 8-bit mapper state: three 16 KB banks selected by $FFFD-$FFFF.
///
/// Power-on state is banks 0, 1, 2 (the first 48 KB of the ROM in view).
#[derive(Debug, Clone, Copy)]
struct Mapper {
    bank0: usize,
    bank1: usize,
    bank2: usize,
}

impl Default for Mapper {
    fn default() -> Self {
        Self {
            bank0: 0,
            bank1: 1,
            bank2: 2,
        }
    }
}


/// Shared core of both machines.
struct SmsCore {
    cpu: Z80,
    rom: Vec<u8>,
    ram: Box<[u8; RAM_SIZE]>,
    mapper: Mapper,
    pad: InputState,
    halted_for: Option<String>,
}

/// Bus view handed to the CPU: separate field borrows, like the GB core.
struct SmsBus<'a> {
    rom: &'a [u8],
    ram: &'a mut [u8; RAM_SIZE],
    mapper: &'a mut Mapper,
    pad: &'a InputState,
}

impl SmsBus<'_> {
    /// Map a mapper-selected bank, clamping into the ROM (last bank repeats).
    fn bank_index(&self, bank: usize) -> usize {
        let n = self.rom.len().div_ceil(0x4000).max(1);
        let b = match bank {
            0 => self.mapper.bank0,
            1 => self.mapper.bank1,
            _ => self.mapper.bank2,
        };
        b % n
    }
}

impl SmsCore {
    fn new(rom: Vec<u8>) -> Self {
        Self {
            cpu: Z80::new(),
            rom,
            ram: Box::new([0; RAM_SIZE]),
            mapper: Mapper::default(),
            pad: InputState::default(),
            halted_for: None,
        }
    }

}

impl Bus for SmsBus<'_> {
    fn read8(&self, addr: u16) -> u8 {
        match addr {
            // $0000-$3FFF is the fixed first 16 KB of the ROM.
            0x0000..=0x3FFF => *self.rom.get(addr as usize).unwrap_or(&0xFF),
            0x4000..=0x7FFF => *self
                .rom
                .get(self.bank_index(1) * 0x4000 + (addr as usize - 0x4000))
                .unwrap_or(&0xFF),
            0x8000..=0xBFFF => *self
                .rom
                .get(self.bank_index(2) * 0x4000 + (addr as usize - 0x8000))
                .unwrap_or(&0xFF),
            0xC000..=0xDFFF => self.ram[(addr as usize) & (RAM_SIZE - 1)],
            0xE000..=0xFDFF => self.ram[(addr as usize) & (RAM_SIZE - 1)],
            0xFF00..=0xFFFB => self.ram[(addr as usize) & (RAM_SIZE - 1)],
            _ => 0xFF,
        }
    }

    fn write8(&mut self, addr: u16, val: u8) {
        match addr {
            0xC000..=0xFDFF => self.ram[(addr as usize) & (RAM_SIZE - 1)] = val,
            0xFFFD => self.mapper.bank0 = usize::from(val & 0x3F),
            0xFFFE => self.mapper.bank1 = usize::from(val & 0x3F),
            0xFFFF => self.mapper.bank2 = usize::from(val & 0x3F),
            _ => {}
        }
    }

    fn read_io(&self, port: u16) -> u8 {
        match port & 0xFF {
            // Port $DC (SMS) / $C0 (GG): joypad 1, active low.
            0xDC | 0xC0 => {
                let p = self.pad;
                let mut v = 0xFFu8;
                if p.up {
                    v &= !0x01;
                }
                if p.down {
                    v &= !0x02;
                }
                if p.left {
                    v &= !0x04;
                }
                if p.right {
                    v &= !0x08;
                }
                if p.b {
                    v &= !0x10;
                }
                if p.a {
                    v &= !0x20;
                }
                v
            }
            0xDD | 0xC1 => {
                let p = self.pad;
                let mut v = 0xFFu8;
                if p.start {
                    v &= !0x10;
                }
                v
            }
            _ => 0xFF,
        }
    }

    fn write_io(&mut self, _port: u16, _val: u8) {}
}

fn run_core(core: &mut SmsCore) {
    if core.halted_for.is_some() {
        return;
    }
    let SmsCore {
        cpu,
        rom,
        ram,
        mapper,
        pad,
        halted_for,
    } = core;
    let mut cycles = 0u32;
    while cycles < cpu::CYCLES_PER_FRAME {
        let mut bus = SmsBus { rom, ram, mapper, pad };
        match cpu.step(&mut bus) {
            Step::Ran(c) => cycles += c,
            Step::Unimplemented => {
                *halted_for = Some(format!(
                    "istruzione Z80 non implementata a {:04X}",
                    cpu.pc.wrapping_sub(1)
                ));
                return;
            }
        }
    }
}

pub struct Sms {
    core: Option<SmsCore>,
    frame: Frame,
}

pub struct GameGear {
    core: Option<SmsCore>,
    frame: Frame,
}

impl Sms {
    pub fn new() -> Self {
        Self {
            core: None,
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
            core: None,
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
        self.core = Some(SmsCore::new(rom.to_vec()));
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        if let Some(core) = &mut self.core {
            core.cpu.reset();
            *core.ram = [0; RAM_SIZE];
            core.mapper = Mapper::default();
            core.halted_for = None;
        }
    }

    fn run_frame(&mut self) {
        if let Some(core) = &mut self.core {
            run_core(core);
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
            if let Some(core) = &mut self.core {
                core.pad = *pad;
            }
        }
    }

    fn halted(&self) -> bool {
        self.core
            .as_ref()
            .map(|c| c.halted_for.is_some())
            .unwrap_or(false)
    }
}

impl Emulator for GameGear {
    fn name(&self) -> &'static str {
        "Game Gear"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        self.core = Some(SmsCore::new(rom.to_vec()));
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        if let Some(core) = &mut self.core {
            core.cpu.reset();
            *core.ram = [0; RAM_SIZE];
            core.mapper = Mapper::default();
            core.halted_for = None;
        }
    }

    fn run_frame(&mut self) {
        if let Some(core) = &mut self.core {
            run_core(core);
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
            if let Some(core) = &mut self.core {
                core.pad = *pad;
            }
        }
    }

    fn halted(&self) -> bool {
        self.core
            .as_ref()
            .map(|c| c.halted_for.is_some())
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rom::RomInfo;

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
        assert_eq!(sms.core.as_ref().unwrap().cpu.pc, Z80::ENTRY);
        assert_eq!(
            RomInfo::from_bytes(&rom()).as_ref().unwrap().region,
            'J'
        );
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
        assert!(RomInfo::from_bytes(&vec![0u8; 0x1000]).is_none());
    }

    #[test]
    fn ram_is_mirrored_and_writable() {
        let mut sms = Sms::new();
        sms.load_rom(&rom()).unwrap();
        let core = sms.core.as_mut().unwrap();
        core.ram[0x0100] = 0x42;
        let bus = SmsBus {
            rom: &core.rom,
            ram: &mut core.ram,
            mapper: &mut core.mapper,
            pad: &core.pad,
        };
        assert_eq!(bus.read8(0xC100), 0x42);
        assert_eq!(bus.read8(0xD100), 0, "$D100 is a distinct RAM address");
        assert_eq!(bus.read8(0xE100), 0x42, "mirror at $E000");
    }

    #[test]
    fn mapper_selects_upper_banks() {
        // 4 banks of 16 KB, each filled with its bank number.
        let mut r = vec![0u8; 0x10000];
        for bank in 0..4 {
            for i in 0..0x4000 {
                r[bank * 0x4000 + i] = bank as u8;
            }
        }
        let mut sms = Sms::new();
        sms.load_rom(&r).unwrap();
        {
            let core = sms.core.as_mut().unwrap();
            let mut bus = SmsBus {
                rom: &core.rom,
                ram: &mut core.ram,
                mapper: &mut core.mapper,
                pad: &core.pad,
            };
            assert_eq!(bus.read8(0x8000), 2, "bank 2 by default at $8000");
            bus.write8(0xFFFF, 3);
            assert_eq!(bus.read8(0x8000), 3, "mapper switched bank 2");
            bus.write8(0xFFFE, 1);
            assert_eq!(bus.read8(0x4000), 1, "mapper switched bank 1");
        }
    }

    #[test]
    fn joypad_read_active_low() {
        let mut sms = Sms::new();
        sms.load_rom(&rom()).unwrap();
        {
            let core = sms.core.as_mut().unwrap();
            let bus = SmsBus {
                rom: &core.rom,
                ram: &mut core.ram,
                mapper: &mut core.mapper,
                pad: &core.pad,
            };
            assert_eq!(bus.read_io(0xDC), 0xFF);
            assert_eq!(bus.read_io(0xDD), 0xFF);
        }
        sms.set_input(0, &InputState {
            a: true,
            up: true,
            start: true,
            ..InputState::default()
        });
        let core = sms.core.as_mut().unwrap();
        let bus = SmsBus {
            rom: &core.rom,
            ram: &mut core.ram,
            mapper: &mut core.mapper,
            pad: &core.pad,
        };
        assert_eq!(bus.read_io(0xDC), !(0x01 | 0x20));
        assert_eq!(bus.read_io(0xDD), !0x10);
    }

    #[test]
    fn run_frame_executes_code_and_reports_unimplemented() {
        let mut r = rom();
        // Infinite loop at $0000.
        r[0] = 0x18; // JR
        r[1] = 0xFE;
        let mut sms = Sms::new();
        sms.load_rom(&r).unwrap();
        sms.run_frame();
        assert!(!sms.halted());

        r[0] = 0xED;
        r[1] = 0x00; // unimplemented ED op
        let mut sms2 = Sms::new();
        sms2.load_rom(&r).unwrap();
        sms2.run_frame();
        assert!(sms2.halted());
    }

    #[test]
    fn run_frame_without_rom_is_a_noop() {
        let mut sms = Sms::new();
        sms.run_frame();
        assert!(!sms.halted());
    }
}
