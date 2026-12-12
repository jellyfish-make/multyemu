//! Mega Drive / Genesis ROM header parsing.

use std::fmt;

#[derive(Debug)]
pub enum RomError {
    TooSmall { got: usize },
    NoSegaHeader,
}

impl fmt::Display for RomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RomError::TooSmall { got } => {
                write!(f, "ROM too small for a Mega Drive header, got {got} bytes")
            }
            RomError::NoSegaHeader => write!(f, "no 'SEGA' header at $100"),
        }
    }
}

pub struct RomInfo {
    pub domestic_name: String,
    pub overseas_name: String,
    pub region: String,
    pub checksum: u16,
}

fn trim_nulls(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end])
        .trim_end_matches(' ')
        .to_owned()
}

impl RomInfo {
    pub fn from_bytes(rom: &[u8]) -> Result<Self, RomError> {
        if rom.len() < 0x200 {
            return Err(RomError::TooSmall { got: rom.len() });
        }
        if &rom[0x100..0x104] != b"SEGA" {
            return Err(RomError::NoSegaHeader);
        }
        Ok(Self {
            domestic_name: trim_nulls(&rom[0x120..0x150]),
            overseas_name: trim_nulls(&rom[0x150..0x180]),
            region: trim_nulls(&rom[0x1F0..0x1F3]),
            checksum: u16::from_be_bytes([rom[0x18E], rom[0x18F]]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom() -> Vec<u8> {
        let mut rom = vec![0u8; 0x1000];
        rom[0x100..0x110].copy_from_slice(b"SEGA MEGA DRIVE ");
        rom[0x120..0x127].copy_from_slice(b"DOMESTI");
        rom[0x150..0x159].copy_from_slice(b"OVERSEAS ");
        rom[0x1F0..0x1F2].copy_from_slice(b"JU");
        rom[0x18E..0x190].copy_from_slice(&0xBEEFu16.to_be_bytes());
        rom
    }

    #[test]
    fn parses_header() {
        let info = RomInfo::from_bytes(&rom()).unwrap();
        assert_eq!(info.domestic_name, "DOMESTI");
        assert_eq!(info.overseas_name, "OVERSEAS");
        assert_eq!(info.region, "JU");
        assert_eq!(info.checksum, 0xBEEF);
    }

    #[test]
    fn rejects_without_header() {
        let mut rom = rom();
        rom[0x100..0x104].copy_from_slice(b"XXXX");
        assert!(matches!(RomInfo::from_bytes(&rom), Err(RomError::NoSegaHeader)));
    }

    #[test]
    fn rejects_tiny_rom() {
        assert!(matches!(
            RomInfo::from_bytes(&[0u8; 16]),
            Err(RomError::TooSmall { .. })
        ));
    }
}
