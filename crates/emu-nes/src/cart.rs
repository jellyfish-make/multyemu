//! iNES cartridge parsing and mapper support.
//!
//! Supported mappers for now: 0 (NROM, 16KB and 32KB PRG), 1 (MMC1),
//! 2 (UxROM) and 3 (CNROM).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mirroring {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mapper {
    Nrom,
    Mmc1,
    Uxrom,
    Cnrom,
}

impl Mapper {
    pub fn from_id(id: u16) -> Result<Self, CartError> {
        match id {
            0 => Ok(Mapper::Nrom),
            1 => Ok(Mapper::Mmc1),
            2 => Ok(Mapper::Uxrom),
            3 => Ok(Mapper::Cnrom),
            _ => Err(CartError::UnsupportedMapper(id)),
        }
    }
}

#[derive(Debug)]
pub enum CartError {
    NotInes,
    Truncated { expected: usize, got: usize },
    UnsupportedMapper(u16),
    EmptyChr,
}

impl fmt::Display for CartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CartError::NotInes => write!(f, "not an iNES file (bad magic)"),
            CartError::Truncated { expected, got } => {
                write!(f, "ROM truncated: expected {expected} bytes, got {got}")
            }
            CartError::UnsupportedMapper(id) => write!(f, "unsupported mapper {id}"),
            CartError::EmptyChr => write!(f, "ROM has no CHR data (CHR-RAM not supported yet)"),
        }
    }
}

pub struct Cartridge {
    pub prg: Vec<u8>,
    pub chr: Vec<u8>,
    pub mirroring: Mirroring,
    pub mapper: Mapper,
    /// UxROM: selectable 16KB bank at $8000-$BFFF. MMC1: 5-bit PRG bank.
    pub prg_bank: u8,
    /// Cnrom: selectable 8KB CHR bank. MMC1: CHR bank at $0000-$0FFF.
    pub chr_bank: u8,
    /// MMC1: CHR bank at $1000-$1FFF (4KB CHR mode only).
    pub(crate) chr_bank_1: u8,
    /// MMC1: PRG banking mode (bits 2-3 of the control register).
    pub(crate) prg_mode: u8,
    /// MMC1: CHR banking mode (bits 0-1 of the control register).
    pub(crate) chr_mode: u8,
    /// MMC1: serial shift register fed one bit per write to $8000-$FFFF.
    pub(crate) mmc1_latch: u8,
    /// MMC1: bits received since the last 5-bit commit or reset.
    pub(crate) mmc1_count: u8,
}

impl Cartridge {
    /// Parse an iNES image (`.nes` file bytes).
    pub fn from_ines(rom: &[u8]) -> Result<Self, CartError> {
        if rom.len() < 16 || &rom[0..4] != b"NES\x1a" {
            return Err(CartError::NotInes);
        }
        let prg_banks = rom[4] as usize;
        let chr_banks = rom[5] as usize;
        let flags6 = rom[6];
        let flags7 = rom[7];
        let mapper_id = ((flags7 & 0xF0) as u16) | ((flags6 >> 4) as u16);
        let mapper = Mapper::from_id(mapper_id)?;

        // Trainer (512 bytes) sits between the header and PRG.
        let trainer = if flags6 & 0x04 != 0 { 512 } else { 0 };
        let prg_len = prg_banks * 16 * 1024;
        let chr_len = chr_banks * 8 * 1024;
        let expected = 16 + trainer + prg_len + chr_len;
        if rom.len() < expected {
            return Err(CartError::Truncated {
                expected,
                got: rom.len(),
            });
        }
        if chr_banks == 0 {
            return Err(CartError::EmptyChr);
        }

        let prg_start = 16 + trainer;
        let chr_start = prg_start + prg_len;
        let mirroring = if flags6 & 0x01 != 0 {
            Mirroring::Vertical
        } else {
            Mirroring::Horizontal
        };

        Ok(Self {
            prg: rom[prg_start..prg_start + prg_len].to_vec(),
            chr: rom[chr_start..chr_start + chr_len].to_vec(),
            mirroring,
            mapper,
            prg_bank: 0,
            chr_bank: 0,
            chr_bank_1: 0,
            prg_mode: 3,
            chr_mode: 0,
            mmc1_latch: 0,
            mmc1_count: 0,
        })
    }

    /// Reset the mapper bank registers to their power-on state
    /// (called by the console reset, alongside the CPU/PPU reset).
    pub fn reset_banks(&mut self) {
        self.prg_bank = 0;
        self.chr_bank = 0;
        self.chr_bank_1 = 0;
        self.prg_mode = 3;
        self.chr_mode = 0;
        self.mmc1_latch = 0;
        self.mmc1_count = 0;
    }

    /// CPU read from the cartridge ($4020-$FFFF range).
    pub fn read_cpu(&self, addr: u16) -> u8 {
        if addr < 0x8000 {
            return 0;
        }
        match self.mapper {
            Mapper::Nrom | Mapper::Cnrom => {
                self.prg[(addr - 0x8000) as usize % self.prg.len()]
            }
            Mapper::Uxrom => {
                let banks = self.prg.len() / 0x4000;
                if addr < 0xC000 {
                    let bank = (self.prg_bank as usize) % banks;
                    self.prg[bank * 0x4000 + (addr - 0x8000) as usize]
                } else {
                    // Fixed last bank at $C000-$FFFF.
                    self.prg[(banks - 1) * 0x4000 + (addr - 0xC000) as usize]
                }
            }
            Mapper::Mmc1 => {
                let banks = self.prg.len() / 0x4000;
                if self.prg_mode <= 1 {
                    // 32KB mode: one switchable window at $8000-$FFFF.
                    let start = ((self.prg_bank >> 1) as usize * 0x8000) % self.prg.len();
                    self.prg[start + (addr - 0x8000) as usize]
                } else if addr < 0xC000 {
                    // $8000-$BFFF: switchable (mode 3) or fixed first bank (mode 2).
                    let bank = if self.prg_mode == 2 {
                        0
                    } else {
                        (self.prg_bank & 0x0F) as usize % banks
                    };
                    self.prg[bank * 0x4000 + ((addr & 0x3FFF) as usize)]
                } else {
                    // $C000-$FFFF: switchable (mode 2) or fixed last bank (mode 3).
                    let bank = if self.prg_mode == 2 {
                        (self.prg_bank & 0x0F) as usize % banks
                    } else {
                        banks - 1
                    };
                    self.prg[bank * 0x4000 + ((addr & 0x3FFF) as usize)]
                }
            }
        }
    }

    /// Mapper bank registers live in the $8000-$FFFF write range.
    pub fn write_cpu(&mut self, addr: u16, val: u8) {
        if addr < 0x8000 {
            return;
        }
        match self.mapper {
            Mapper::Uxrom => self.prg_bank = val & 0x0F,
            Mapper::Cnrom => self.chr_bank = val & 0x03,
            Mapper::Mmc1 => self.mmc1_write(addr, val),
            Mapper::Nrom => {}
        }
    }

    /// MMC1: five writes to $8000-$FFFF shift one bit each into the latch;
    /// the fifth write commits the 5-bit value to the register selected by
    /// the address range. A write with bit 7 set clears the shift state.
    fn mmc1_write(&mut self, addr: u16, val: u8) {
        if val & 0x80 != 0 {
            self.mmc1_latch = 0;
            self.mmc1_count = 0;
            self.prg_mode = 3;
            return;
        }
        self.mmc1_latch = (self.mmc1_latch >> 1) | ((val & 0x01) << 4);
        self.mmc1_count += 1;
        if self.mmc1_count < 5 {
            return;
        }
        let data = self.mmc1_latch & 0x1F;
        match addr & 0xE000 {
            0x8000 => {
                // Control: D0 CHR mode, D1-D2 PRG mode, D3-D4 mirroring.
                self.chr_mode = data & 0x01;
                self.prg_mode = (data >> 1) & 0x03;
                self.mirroring = match (data >> 3) & 0x03 {
                    2 => Mirroring::Vertical,
                    _ => Mirroring::Horizontal,
                };
            }
            0xA000 => self.chr_bank = data & 0x1F,
            0xC000 => self.chr_bank_1 = data & 0x1F,
            0xE000 => self.prg_bank = data & 0x1F,
            _ => {}
        }
        self.mmc1_latch = 0;
        self.mmc1_count = 0;
    }

    /// PPU read from CHR ROM ($0000-$1FFF), banked on Cnrom and MMC1.
    pub fn read_chr(&self, addr: u16) -> u8 {
        match self.mapper {
            Mapper::Cnrom => {
                let banks = self.chr.len() / 0x2000;
                let bank = (self.chr_bank as usize) % banks;
                self.chr[bank * 0x2000 + (addr & 0x1FFF) as usize]
            }
            Mapper::Mmc1 => {
                if self.chr_mode & 0x01 == 0 {
                    // 8KB mode: both 4KB windows use the same 8KB bank.
                    let start = ((self.chr_bank >> 1) as usize * 0x2000) % self.chr.len();
                    self.chr[start + (addr & 0x1FFF) as usize]
                } else {
                    // 4KB mode: two independent 4KB banks.
                    let bank = if addr < 0x1000 {
                        self.chr_bank
                    } else {
                        self.chr_bank_1
                    };
                    let start = (bank as usize * 0x1000) % self.chr.len();
                    self.chr[start + (addr & 0x0FFF) as usize]
                }
            }
            _ => self.chr[(addr as usize) & 0x1FFF],
        }
    }

    pub fn write_chr(&mut self, _addr: u16, _val: u8) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ines(prg_banks: u8, chr_banks: u8, flags6: u8) -> Vec<u8> {
        let mut rom = vec![0u8; 16];
        rom[0..4].copy_from_slice(b"NES\x1a");
        rom[4] = prg_banks;
        rom[5] = chr_banks;
        rom[6] = flags6;
        rom.extend(std::iter::repeat(0xAA).take(prg_banks as usize * 16384));
        rom.extend(std::iter::repeat(0xBB).take(chr_banks as usize * 8192));
        rom
    }

    #[test]
    fn parses_nrom_256() {
        let cart = Cartridge::from_ines(&ines(2, 1, 0x00)).unwrap();
        assert_eq!(cart.prg.len(), 32768);
        assert_eq!(cart.chr.len(), 8192);
        assert_eq!(cart.mapper, Mapper::Nrom);
        assert_eq!(cart.mirroring, Mirroring::Horizontal);
        assert_eq!(cart.read_cpu(0x8000), 0xAA);
        assert_eq!(cart.read_cpu(0xFFFF), 0xAA);
    }

    #[test]
    fn nrom_16_mirrored() {
        let cart = Cartridge::from_ines(&ines(1, 1, 0x01)).unwrap();
        assert_eq!(cart.prg.len(), 16384);
        assert_eq!(cart.read_cpu(0x8000), 0xAA);
        assert_eq!(cart.read_cpu(0xBFFF), 0xAA);
        assert_eq!(cart.read_cpu(0xC000), 0xAA);
        assert_eq!(cart.mirroring, Mirroring::Vertical);
    }

    #[test]
    fn rejects_bad_magic() {
        assert!(matches!(
            Cartridge::from_ines(b"NOPE"),
            Err(CartError::NotInes)
        ));
    }

    fn mmc1() -> Cartridge {
        // 8 PRG banks of 16KB and 2 CHR banks of 8KB, each 16KB PRG bank
        // filled with its own index.
        let mut rom = ines(8, 2, 0x00);
        rom[6] = (rom[6] & 0x0F) | 0x10; // mapper 1
        let mut cart = Cartridge::from_ines(&rom).unwrap();
        for bank in 0..8usize {
            for i in 0..0x4000 {
                cart.prg[bank * 0x4000 + i] = bank as u8;
            }
        }
        cart
    }

    /// Feed a 5-bit value into an MMC1 register, LSB first.
    fn mmc1_write(cart: &mut Cartridge, addr: u16, val: u8) {
        for i in 0..5 {
            cart.write_cpu(addr, (val >> i) & 1);
        }
    }

    #[test]
    fn mmc1_default_maps_switchable_first_and_fixed_last() {
        let mut cart = mmc1();
        assert_eq!(cart.read_cpu(0x8000), 0);
        assert_eq!(cart.read_cpu(0xBFFF), 0);
        assert_eq!(cart.read_cpu(0xC000), 7);
        assert_eq!(cart.read_cpu(0xFFFF), 7);
        mmc1_write(&mut cart, 0xE000, 3);
        assert_eq!(cart.read_cpu(0x8000), 3);
        assert_eq!(cart.read_cpu(0xC000), 7);
    }

    #[test]
    fn mmc1_reset_write_clears_shift_state() {
        let mut cart = mmc1();
        // Three stray bits, then a reset write, then bank 2: must land as 2.
        cart.write_cpu(0xE000, 1);
        cart.write_cpu(0xE000, 1);
        cart.write_cpu(0xE000, 1);
        cart.write_cpu(0xE000, 0x80);
        mmc1_write(&mut cart, 0xE000, 2);
        assert_eq!(cart.read_cpu(0x8000), 2);
    }

    #[test]
    fn mmc1_control_switches_prg_mode_and_mirroring() {
        let mut cart = mmc1();
        mmc1_write(&mut cart, 0x8000, 0x1C); // chr 8K, prg mode 3, mirroring horizontal
        assert_eq!(cart.mirroring, Mirroring::Horizontal);
        mmc1_write(&mut cart, 0x8000, 0x12); // prg mode 0 (32KB), vertical mirroring
        assert_eq!(cart.mirroring, Mirroring::Vertical);
        mmc1_write(&mut cart, 0xE000, 2); // 32KB window = 16KB banks 2-3
        assert_eq!(cart.read_cpu(0x8000), 2);
        assert_eq!(cart.read_cpu(0xFFFF), 3);
    }

    #[test]
    fn mmc1_chr_banking() {
        let mut cart = mmc1();
        for i in 0..0x1000 {
            cart.chr[i] = 0x11;
            cart.chr[0x1000 + i] = 0x22;
            cart.chr[0x2000 + i] = 0x33;
            cart.chr[0x3000 + i] = 0x44;
        }
        // 8KB mode, bank 1 (chr_bank=2): both halves show the second 8KB bank.
        mmc1_write(&mut cart, 0xA000, 2);
        assert_eq!(cart.read_chr(0x0000), 0x33);
        assert_eq!(cart.read_chr(0x1FFF), 0x44);
        // 4KB mode: independent 4KB banks.
        mmc1_write(&mut cart, 0x8000, 0x1F); // chr mode 1
        mmc1_write(&mut cart, 0xA000, 0);
        mmc1_write(&mut cart, 0xC000, 1);
        assert_eq!(cart.read_chr(0x0000), 0x11);
        assert_eq!(cart.read_chr(0x0FFF), 0x11);
        assert_eq!(cart.read_chr(0x1000), 0x22);
        assert_eq!(cart.read_chr(0x1FFF), 0x22);
    }

    #[test]
    fn mapper_1_is_accepted() {
        let mut rom = ines(2, 1, 0x00);
        rom[6] |= 0x10; // mapper 1
        let cart = Cartridge::from_ines(&rom).unwrap();
        assert_eq!(cart.mapper, Mapper::Mmc1);
    }

    fn uxrom() -> Cartridge {
        // 4 PRG banks of 16KB, each filled with its own index.
        let mut rom = ines(4, 1, 0x01);
        rom[6] = (rom[6] & 0x0F) | 0x20; // mapper 2, vertical mirroring
        let mut cart = Cartridge::from_ines(&rom).unwrap();
        for bank in 0..4usize {
            for i in 0..0x4000 {
                cart.prg[bank * 0x4000 + i] = bank as u8;
            }
        }
        cart
    }

    #[test]
    fn uxrom_switches_banks_and_fixes_last() {
        let mut cart = uxrom();
        assert_eq!(cart.read_cpu(0x8000), 0);
        assert_eq!(cart.read_cpu(0xC000), 3);
        cart.write_cpu(0x8000, 1);
        assert_eq!(cart.read_cpu(0x8000), 1);
        assert_eq!(cart.read_cpu(0xBFFF), 1);
        assert_eq!(cart.read_cpu(0xC000), 3);
        cart.write_cpu(0x8000, 2);
        assert_eq!(cart.read_cpu(0x8000), 2);
    }

    #[test]
    fn cnrom_switches_chr() {
        let mut rom = ines(1, 2, 0x00);
        rom[6] = (rom[6] & 0x0F) | 0x30; // mapper 3
        let mut cart = Cartridge::from_ines(&rom).unwrap();
        for i in 0..0x2000 {
            cart.chr[i] = 0x11;
            cart.chr[0x2000 + i] = 0x22;
        }
        assert_eq!(cart.read_chr(0x0000), 0x11);
        cart.write_cpu(0x8000, 1);
        assert_eq!(cart.read_chr(0x0000), 0x22);
        assert_eq!(cart.read_chr(0x1FFF), 0x22);
    }
}
