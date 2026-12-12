//! SNES ROM detection.
//!
//! Locates the cartridge header by trying the standard LoROM / HiROM
//! offsets and validating the checksum pair (complement XOR checksum
//! must equal $FFFF).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RomMap {
    Lorom,
    Hirom,
}

#[derive(Debug)]
pub enum CartError {
    TooSmall { got: usize },
    HeaderNotFound,
}

impl fmt::Display for CartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CartError::TooSmall { got } => {
                write!(f, "ROM too small to contain a SNES header, got {got} bytes")
            }
            CartError::HeaderNotFound => {
                write!(f, "no valid SNES header found (LoROM or HiROM)")
            }
        }
    }
}

pub struct Cartridge {
    pub title: String,
    pub map: RomMap,
    pub checksum: u16,
    pub rom: Vec<u8>,
}

fn trim_nulls(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// Candidate header offsets (offset of the title, i.e. $FFB0/$7FB0 file
/// positions of the $FFC0/$7FC0 header addresses).
const CANDIDATES: &[(usize, RomMap)] = &[
    (0x7FC0, RomMap::Lorom),
    (0xFFC0, RomMap::Hirom),
    (0x40FFC0, RomMap::Hirom),
];

impl Cartridge {
    pub fn from_bytes(rom: &[u8]) -> Result<Self, CartError> {
        if rom.len() < 0x8000 {
            return Err(CartError::TooSmall { got: rom.len() });
        }
        for &(off, map) in CANDIDATES {
            let Some(h) = rom.get(off..off + 0x30) else {
                continue;
            };
            let complement = u16::from_le_bytes([h[0x1C], h[0x1D]]);
            let checksum = u16::from_le_bytes([h[0x1E], h[0x1F]]);
            if complement ^ checksum == 0xFFFF {
                return Ok(Self {
                    title: trim_nulls(&h[0..21]),
                    map,
                    checksum,
                    rom: rom.to_vec(),
                });
            }
        }
        Err(CartError::HeaderNotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header_bytes() -> [u8; 0x30] {
        let mut h = [0u8; 0x30];
        h[0..5].copy_from_slice(b"TITLE");
        h[0x1C] = 0x34; // complement $1234
        h[0x1D] = 0x12;
        h[0x1E] = 0xCB; // checksum $EDCB
        h[0x1F] = 0xED;
        h
    }

    #[test]
    fn detects_lorom() {
        let mut rom = vec![0u8; 0x8000];
        rom[0x7FC0..0x7FF0].copy_from_slice(&header_bytes());
        let cart = Cartridge::from_bytes(&rom).unwrap();
        assert_eq!(cart.map, RomMap::Lorom);
        assert_eq!(cart.title, "TITLE");
        assert_eq!(cart.checksum, 0xEDCB);
    }

    #[test]
    fn detects_hirom() {
        let mut rom = vec![0u8; 0x10000];
        rom[0xFFC0..0xFFF0].copy_from_slice(&header_bytes());
        let cart = Cartridge::from_bytes(&rom).unwrap();
        assert_eq!(cart.map, RomMap::Hirom);
    }

    #[test]
    fn rejects_headerless_rom() {
        let rom = vec![0u8; 0x8000];
        assert!(matches!(
            Cartridge::from_bytes(&rom),
            Err(CartError::HeaderNotFound)
        ));
    }

    #[test]
    fn rejects_tiny_rom() {
        assert!(matches!(
            Cartridge::from_bytes(&[0u8; 100]),
            Err(CartError::TooSmall { .. })
        ));
    }
}
