//! Sega 8-bit ROM header ("TMR SEGA") and region parsing.
//!
//! Many SMS and Game Gear ROMs carry the header at $7FF0; some don't.
//! Parsing is therefore optional: a ROM without the header is accepted
//! and just has no metadata.

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RomInfo {
    pub checksum: u16,
    /// SMS Japan / SMS Export / GG Japan / GG Export / Europe.
    pub region: char,
}

fn trim_padding(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_matches(|c| c == '\0' || c == ' ')
        .to_owned()
}

impl RomInfo {
    /// Parse the header at $7FF0 if the ROM is large enough and carries it.
    pub fn from_bytes(rom: &[u8]) -> Option<RomInfo> {
        if rom.len() < 0x8000 {
            return None;
        }
        if &rom[0x7FF0..0x7FF8] != b"TMR SEGA" {
            return None;
        }
        Some(RomInfo {
            checksum: u16::from_be_bytes([rom[0x7FFA], rom[0x7FFB]]),
            region: trim_padding(&rom[0x7FFF..0x8000]).chars().next()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom_with_header() -> Vec<u8> {
        let mut rom = vec![0u8; 0x8000];
        rom[0x7FF0..0x7FF8].copy_from_slice(b"TMR SEGA");
        rom[0x7FFA..0x7FFC].copy_from_slice(&0x1234u16.to_be_bytes());
        rom[0x7FFF] = b'F';
        rom
    }

    #[test]
    fn parses_header() {
        let info = RomInfo::from_bytes(&rom_with_header()).unwrap();
        assert_eq!(info.checksum, 0x1234);
        assert_eq!(info.region, 'F');
    }

    #[test]
    fn headerless_rom_has_no_info() {
        assert_eq!(RomInfo::from_bytes(&vec![0u8; 0x8000]), None);
        assert_eq!(RomInfo::from_bytes(&vec![0u8; 0x1000]), None);
    }
}
