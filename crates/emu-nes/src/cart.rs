//! iNES cartridge parsing and mapper support.
//!
//! Supported mappers for now: 0 (NROM, 16KB and 32KB PRG).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mirroring {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mapper {
    Nrom,
    Uxrom,
    Cnrom,
}

impl Mapper {
    pub fn from_id(id: u16) -> Result<Self, CartError> {
        match id {
            0 => Ok(Mapper::Nrom),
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
    /// UxROM: selectable 16KB bank at $8000-$BFFF.
    pub prg_bank: u8,
    /// Cnrom: selectable 8KB CHR bank.
    pub chr_bank: u8,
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
        })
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
            Mapper::Nrom => {}
        }
    }

    /// PPU read from CHR ROM ($0000-$1FFF), banked on Cnrom.
    pub fn read_chr(&self, addr: u16) -> u8 {
        match self.mapper {
            Mapper::Cnrom => {
                let banks = self.chr.len() / 0x2000;
                let bank = (self.chr_bank as usize) % banks;
                self.chr[bank * 0x2000 + (addr & 0x1FFF) as usize]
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

    #[test]
    fn rejects_mapper_1() {
        let mut rom = ines(2, 1, 0x00);
        rom[6] |= 0x10; // mapper 1
        assert!(matches!(
            Cartridge::from_ines(&rom),
            Err(CartError::UnsupportedMapper(1))
        ));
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
