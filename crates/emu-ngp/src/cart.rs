//! Neo Geo Pocket / Color cartridge header.
//!
//! At $0024 the ROM carries either "LICENSED BY SNK CORPORATION" or
//! " UNLICENSED " (padded with spaces), and at $0040 the game title.
//! The detection keeps it simple: check the first bytes of the licensing
//! string and copy the title.

pub struct RomInfo {
    pub licensed: bool,
    pub title: String,
}

impl RomInfo {
    pub fn from_bytes(rom: &[u8]) -> Option<RomInfo> {
        if rom.len() < 0x50 {
            return None;
        }
        let licensed = match &rom[0x24..0x2C] {
            b"LICENSED" => true,
            b" UNLICEN" => false,
            _ => return None,
        };
        let title = String::from_utf8_lossy(&rom[0x40..0x4C])
            .trim_end_matches('\0')
            .trim()
            .to_string();
        Some(RomInfo { licensed, title })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom_with(licence: &[u8], title: &[u8]) -> Vec<u8> {
        let mut rom = vec![0u8; 0x10000];
        rom[0x24..0x24 + licence.len()].copy_from_slice(licence);
        rom[0x40..0x40 + title.len()].copy_from_slice(title);
        rom
    }

    #[test]
    fn licensed_header_is_detected() {
        let rom = rom_with(b"LICENSED BY SNK CORPORATION", b"SONICPOCKET");
        let info = RomInfo::from_bytes(&rom).expect("header expected");
        assert!(info.licensed);
        assert_eq!(info.title, "SONICPOCKET");
    }

    #[test]
    fn unlicensed_header_is_detected() {
        let rom = rom_with(b" UNLICENSED ", b"COOL");
        let info = RomInfo::from_bytes(&rom).expect("header expected");
        assert!(!info.licensed);
        assert_eq!(info.title, "COOL");
    }

    #[test]
    fn foreign_rom_is_rejected() {
        assert!(RomInfo::from_bytes(&vec![0u8; 0x1000]).is_none());
    }
}
