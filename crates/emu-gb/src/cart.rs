//! Game Boy cartridge header parsing, MBC detection and banking.
//!
//! Validates the header checksum ($134-$14C), maps the cartridge type byte
//! ($147) to a mapper family and implements ROM/RAM banking for MBC1
//! (plus the unbanked types). The Nintendo logo is deliberately *not*
//! verified: it is copyrighted data we do not embed.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mbc {
    NoMbc,
    Mbc1,
    Mbc2,
    Mbc3,
    Mbc5,
    RomRam,
}

#[derive(Debug)]
pub enum CartError {
    TooSmall { got: usize },
    BadChecksum { expected: u8, got: u8 },
    UnsupportedCartType(u8),
}

impl fmt::Display for CartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CartError::TooSmall { got } => {
                write!(f, "ROM too small for a GB header, got {got} bytes")
            }
            CartError::BadChecksum { expected, got } => {
                write!(f, "header checksum mismatch: expected {expected:#04x}, got {got:#04x}")
            }
            CartError::UnsupportedCartType(t) => write!(f, "unsupported cartridge type {t:#04x}"),
        }
    }
}

pub struct Cartridge {
    pub title: String,
    pub mbc: Mbc,
    pub rom: Vec<u8>,
    pub ram: Vec<u8>,
    ram_enabled: bool,
    /// MBC1: 5-bit ROM bank number ($2000-$3FFF writes).
    rom_bank: u8,
    /// MBC1: 2-bit bank/upper-ROM-bits register ($4000-$5FFF writes).
    bank2: u8,
    /// MBC1: false = ROM banking mode, true = RAM banking mode.
    mode_ram: bool,
}

fn trim_nulls(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn mbc_of(cart_type: u8) -> Option<Mbc> {
    Some(match cart_type {
        0x00 => Mbc::NoMbc,
        0x08 | 0x09 => Mbc::RomRam,
        0x01 | 0x02 | 0x03 => Mbc::Mbc1,
        0x05 | 0x06 => Mbc::Mbc2,
        0x0F..=0x13 => Mbc::Mbc3,
        0x19..=0x1E => Mbc::Mbc5,
        _ => return None,
    })
}

fn ram_size_of(size_byte: u8) -> usize {
    match size_byte {
        1 => 0x800,   // 2 KB
        2 => 0x2000,  // 8 KB
        3 => 0x8000,  // 32 KB
        4 => 0x20000, // 128 KB
        5 => 0x10000, // 64 KB
        _ => 0,
    }
}

impl Cartridge {
    pub fn from_bytes(rom: &[u8]) -> Result<Self, CartError> {
        if rom.len() < 0x150 {
            return Err(CartError::TooSmall { got: rom.len() });
        }
        let mut x = 0u8;
        for &b in &rom[0x134..=0x14C] {
            x = x.wrapping_sub(b).wrapping_sub(1);
        }
        let got = rom[0x14D];
        if x != got {
            return Err(CartError::BadChecksum { expected: x, got });
        }
        let cart_type = rom[0x147];
        let mbc = mbc_of(cart_type).ok_or(CartError::UnsupportedCartType(cart_type))?;
        Ok(Self {
            title: trim_nulls(&rom[0x134..0x144]),
            mbc,
            rom: rom.to_vec(),
            ram: vec![0; ram_size_of(rom[0x149])],
            ram_enabled: false,
            rom_bank: 1,
            bank2: 0,
            mode_ram: false,
        })
    }

    fn rom_banks(&self) -> usize {
        self.rom.len() / 0x4000
    }

    /// MBC1 effective ROM bank for the $4000-$7FFF window.
    fn mbc1_rom_bank(&self) -> usize {
        let mut low = self.rom_bank & 0x1F;
        if low == 0 {
            low = 1;
        }
        let bank = ((self.bank2 as usize) << 5) | low as usize;
        bank % self.rom_banks()
    }

    /// CPU read from the ROM area ($0000-$7FFF).
    pub fn read_rom(&self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x3FFF => {
                if self.mbc == Mbc::Mbc1 && self.mode_ram {
                    let bank = self.bank2 as usize;
                    let base = bank * 0x4000;
                    if base + (addr as usize) < self.rom.len() {
                        self.rom[base + addr as usize]
                    } else {
                        0xFF
                    }
                } else {
                    self.rom[addr as usize]
                }
            }
            0x4000..=0x7FFF => {
                let bank = match self.mbc {
                    Mbc::Mbc1 => self.mbc1_rom_bank(),
                    _ => 1 % self.rom_banks(),
                };
                let offset = bank * 0x4000 + (addr as usize - 0x4000);
                self.rom[offset.min(self.rom.len() - 1)]
            }
            _ => 0xFF,
        }
    }

    /// CPU write to the ROM area: mapper register commands.
    pub fn write_rom(&mut self, addr: u16, val: u8) {
        if self.mbc != Mbc::Mbc1 {
            return;
        }
        match addr {
            0x0000..=0x1FFF => self.ram_enabled = val & 0x0F == 0x0A,
            0x2000..=0x3FFF => self.rom_bank = val & 0x1F,
            0x4000..=0x5FFF => self.bank2 = val & 0x03,
            0x6000..=0x7FFF => self.mode_ram = val & 0x01 != 0,
            _ => {}
        }
    }

    fn ram_bank(&self) -> usize {
        if self.mbc == Mbc::Mbc1 && self.mode_ram {
            self.bank2 as usize
        } else {
            0
        }
    }

    /// CPU read from cartridge RAM ($A000-$BFFF).
    pub fn read_ram(&self, addr: u16) -> u8 {
        if self.ram.is_empty() || (self.mbc == Mbc::Mbc1 && !self.ram_enabled) {
            return 0xFF;
        }
        let offset = self.ram_bank() * 0x2000 + (addr as usize - 0xA000);
        self.ram[offset.min(self.ram.len() - 1)]
    }

    /// CPU write to cartridge RAM ($A000-$BFFF).
    pub fn write_ram(&mut self, addr: u16, val: u8) {
        if self.ram.is_empty() || (self.mbc == Mbc::Mbc1 && !self.ram_enabled) {
            return;
        }
        let offset = self.ram_bank() * 0x2000 + (addr as usize - 0xA000);
        if offset < self.ram.len() {
            self.ram[offset] = val;
        }
    }

    pub fn reset_banks(&mut self) {
        self.ram_enabled = false;
        self.rom_bank = 1;
        self.bank2 = 0;
        self.mode_ram = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header_rom(cart_type: u8, rom_banks: usize, ram_size: u8) -> Vec<u8> {
        let mut rom = vec![0u8; rom_banks * 0x4000];
        rom[0x134..0x138].copy_from_slice(b"TEST");
        rom[0x147] = cart_type;
        rom[0x149] = ram_size;
        let mut x = 0u8;
        for &b in &rom[0x134..=0x14C] {
            x = x.wrapping_sub(b).wrapping_sub(1);
        }
        rom[0x14D] = x;
        for bank in 0..rom_banks {
            let start = if bank == 0 { 0x150 } else { 0 };
            for i in start..0x4000 {
                rom[bank * 0x4000 + i] = bank as u8;
            }
        }
        rom
    }

    #[test]
    fn parses_no_mbc() {
        let cart = Cartridge::from_bytes(&header_rom(0x00, 2, 0)).unwrap();
        assert_eq!(cart.title, "TEST");
        assert_eq!(cart.mbc, Mbc::NoMbc);
    }

    #[test]
    fn detects_mbc1_and_mbc5() {
        assert_eq!(Cartridge::from_bytes(&header_rom(0x01, 2, 0)).unwrap().mbc, Mbc::Mbc1);
        assert_eq!(Cartridge::from_bytes(&header_rom(0x19, 2, 0)).unwrap().mbc, Mbc::Mbc5);
        assert_eq!(Cartridge::from_bytes(&header_rom(0x10, 2, 0)).unwrap().mbc, Mbc::Mbc3);
    }

    #[test]
    fn rejects_bad_checksum() {
        let mut rom = header_rom(0x00, 2, 0);
        rom[0x14D] ^= 0xFF;
        assert!(matches!(
            Cartridge::from_bytes(&rom),
            Err(CartError::BadChecksum { .. })
        ));
    }

    #[test]
    fn rejects_unknown_cart_type() {
        assert!(matches!(
            Cartridge::from_bytes(&header_rom(0xAA, 2, 0)),
            Err(CartError::UnsupportedCartType(0xAA))
        ));
    }

    #[test]
    fn rejects_tiny_rom() {
        assert!(matches!(
            Cartridge::from_bytes(&[0u8; 8]),
            Err(CartError::TooSmall { .. })
        ));
    }

    #[test]
    fn mbc1_switches_rom_banks() {
        let mut cart = Cartridge::from_bytes(&header_rom(0x01, 8, 0)).unwrap();
        assert_eq!(cart.read_rom(0x4000), 1, "default bank is 1");
        cart.write_rom(0x2000, 3);
        assert_eq!(cart.read_rom(0x4000), 3);
        assert_eq!(cart.read_rom(0x7FFF), 3);
        cart.write_rom(0x2000, 0);
        assert_eq!(cart.read_rom(0x4000), 1, "bank 0 maps to bank 1");
    }

    #[test]
    fn mbc1_bank2_extends_bank_number() {
        // 128 banks of 16KB: bank2 (2 bits) becomes bits 5-6 of the bank
        // number, so low5=1 + bank2=2 gives bank 65.
        let mut cart = Cartridge::from_bytes(&header_rom(0x01, 128, 0)).unwrap();
        cart.write_rom(0x2000, 1);
        cart.write_rom(0x4000, 2);
        assert_eq!(cart.read_rom(0x4000), 65);
    }

    #[test]
    fn mbc1_ram_banking_mode() {
        let mut cart = Cartridge::from_bytes(&header_rom(0x03, 2, 3)).unwrap(); // 32KB RAM
        assert_eq!(cart.read_ram(0xA000), 0xFF, "RAM disabled reads open bus");
        cart.write_rom(0x0000, 0x0A); // enable RAM
        assert_eq!(cart.read_ram(0xA000), 0x00);
        cart.write_ram(0xA000, 0x42);
        assert_eq!(cart.read_ram(0xA000), 0x42);
        // Mode 1: bank2 selects the 8KB RAM bank.
        cart.write_rom(0x6000, 0x01);
        cart.write_rom(0x4000, 0x01);
        assert_eq!(cart.read_ram(0xA000), 0x00, "bank 1 is untouched");
        cart.write_ram(0xA000, 0x77);
        cart.write_rom(0x4000, 0x00);
        assert_eq!(cart.read_ram(0xA000), 0x42, "bank 0 kept its value");
        assert_eq!(cart.read_ram(0xA000 + 0x2000), 0x77, "via bank 0 window");
    }

    #[test]
    fn mbc1_ram_mode_reads_upper_rom_in_low_area() {
        let mut cart = Cartridge::from_bytes(&header_rom(0x01, 128, 0)).unwrap();
        cart.write_rom(0x6000, 0x01); // RAM banking mode
        cart.write_rom(0x4000, 0x02); // bank2 = 2
        assert_eq!(cart.read_rom(0x0000), 2, "bank2 selects the low-area bank");
        cart.write_rom(0x6000, 0x00);
        assert_eq!(cart.read_rom(0x0000), 0);
    }

    #[test]
    fn no_mbc_reads_bank_zero_only() {
        let mut cart = Cartridge::from_bytes(&header_rom(0x00, 2, 0)).unwrap();
        assert_eq!(cart.read_rom(0x0000), 0);
        assert_eq!(cart.read_rom(0x7FFF), 1);
        cart.write_rom(0x2000, 5); // ignored
        assert_eq!(cart.read_rom(0x4000), 1);
    }

    #[test]
    fn reset_banks_restores_defaults() {
        let mut cart = Cartridge::from_bytes(&header_rom(0x01, 8, 2)).unwrap();
        cart.write_rom(0x2000, 5);
        cart.write_rom(0x0000, 0x0A);
        cart.reset_banks();
        assert_eq!(cart.read_rom(0x4000), 1);
        assert_eq!(cart.read_ram(0xA000), 0xFF, "RAM disabled again");
    }
}
