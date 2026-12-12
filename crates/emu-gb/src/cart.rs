//! Game Boy cartridge header parsing and MBC detection.
//!
//! Validates the header checksum ($134-$14C) and maps the cartridge type
//! byte ($147) to a mapper family. The Nintendo logo is deliberately *not*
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
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header_rom(cart_type: u8) -> Vec<u8> {
        let mut rom = vec![0u8; 0x8000];
        rom[0x134..0x138].copy_from_slice(b"TEST");
        rom[0x147] = cart_type;
        let mut x = 0u8;
        for &b in &rom[0x134..=0x14C] {
            x = x.wrapping_sub(b).wrapping_sub(1);
        }
        rom[0x14D] = x;
        rom
    }

    #[test]
    fn parses_no_mbc() {
        let cart = Cartridge::from_bytes(&header_rom(0x00)).unwrap();
        assert_eq!(cart.title, "TEST");
        assert_eq!(cart.mbc, Mbc::NoMbc);
    }

    #[test]
    fn detects_mbc1_and_mbc5() {
        assert_eq!(Cartridge::from_bytes(&header_rom(0x01)).unwrap().mbc, Mbc::Mbc1);
        assert_eq!(Cartridge::from_bytes(&header_rom(0x19)).unwrap().mbc, Mbc::Mbc5);
        assert_eq!(Cartridge::from_bytes(&header_rom(0x10)).unwrap().mbc, Mbc::Mbc3);
    }

    #[test]
    fn rejects_bad_checksum() {
        let mut rom = header_rom(0x00);
        rom[0x14D] ^= 0xFF;
        assert!(matches!(
            Cartridge::from_bytes(&rom),
            Err(CartError::BadChecksum { .. })
        ));
    }

    #[test]
    fn rejects_unknown_cart_type() {
        assert!(matches!(
            Cartridge::from_bytes(&header_rom(0xAA)),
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
}
