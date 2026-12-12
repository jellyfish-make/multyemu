//! GBA cartridge parsing.
//!
//! Validates the 192-byte ROM header (title, game code, header checksum).
//! The Nintendo logo bitmap is deliberately *not* verified: it is
//! copyrighted data we do not embed.

use std::fmt;

pub const HEADER_LEN: usize = 192;

#[derive(Debug)]
pub enum CartError {
    TooSmall { got: usize },
    BadChecksum { expected: u8, got: u8 },
}

impl fmt::Display for CartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CartError::TooSmall { got } => {
                write!(f, "ROM too small: need at least {HEADER_LEN} bytes, got {got}")
            }
            CartError::BadChecksum { expected, got } => {
                write!(f, "header checksum mismatch: expected {expected:#04x}, got {got:#04x}")
            }
        }
    }
}

pub struct Cartridge {
    pub title: String,
    pub game_code: String,
    pub rom: Vec<u8>,
}

fn trim_nulls(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

impl Cartridge {
    pub fn from_bytes(rom: &[u8]) -> Result<Self, CartError> {
        if rom.len() < HEADER_LEN {
            return Err(CartError::TooSmall { got: rom.len() });
        }
        let mut sum = 0u8;
        for &b in &rom[0xA0..0xBD] {
            sum = sum.wrapping_add(b);
        }
        let expected = 0x19u8.wrapping_add(sum).wrapping_neg();
        let got = rom[0xBD];
        if got != expected {
            return Err(CartError::BadChecksum { expected, got });
        }
        Ok(Self {
            title: trim_nulls(&rom[0xA0..0xAC]),
            game_code: trim_nulls(&rom[0xAC..0xB0]),
            rom: rom.to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header_rom() -> Vec<u8> {
        let mut rom = vec![0u8; 1024];
        rom[0xA0..0xA4].copy_from_slice(b"TEST");
        rom[0xAC..0xB0].copy_from_slice(b"ABCD");
        let mut sum = 0u8;
        for &b in &rom[0xA0..0xBD] {
            sum = sum.wrapping_add(b);
        }
        rom[0xBD] = 0x19u8.wrapping_add(sum).wrapping_neg();
        rom
    }

    #[test]
    fn parses_valid_header() {
        let cart = Cartridge::from_bytes(&header_rom()).unwrap();
        assert_eq!(cart.title, "TEST");
        assert_eq!(cart.game_code, "ABCD");
    }

    #[test]
    fn rejects_bad_checksum() {
        let mut rom = header_rom();
        rom[0xBD] ^= 0xFF;
        assert!(matches!(
            Cartridge::from_bytes(&rom),
            Err(CartError::BadChecksum { .. })
        ));
    }

    #[test]
    fn rejects_small_rom() {
        assert!(matches!(
            Cartridge::from_bytes(&[0u8; 10]),
            Err(CartError::TooSmall { got: 10 })
        ));
    }
}
