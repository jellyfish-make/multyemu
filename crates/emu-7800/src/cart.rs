//! Atari 7800 cartridge header (the 128 bytes before the end of the ROM).
//!
//! Byte 0 of the header region signals an active header (0x03), bytes 1-8
//! hold the magic "ATARI7800", then title, date, cart type and controller
//! configuration. Headerless ROMs (plain 2600-style banks) are accepted
//! too, like the SMS module accepts headerless dumps.

pub struct RomInfo {
    pub title: String,
    /// Raw cart-type byte (0 = normal, 1 = SuperGame, ... POKEY variants).
    pub cart_type: u8,
}

impl RomInfo {
    pub fn from_bytes(rom: &[u8]) -> Option<RomInfo> {
        if rom.len() < 128 {
            return None;
        }
        let head = &rom[rom.len() - 128..];
        if head[0] != 0x03 || &head[1..10] != b"ATARI7800" {
            return None;
        }
        let title = String::from_utf8_lossy(&head[10..54])
            .trim_end_matches(['\0', ' '])
            .to_string();
        Some(RomInfo {
            title,
            cart_type: head[54],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom_with_header() -> Vec<u8> {
        let mut rom = vec![0u8; 0x8000];
        let n = rom.len();
        let head = &mut rom[n - 128..];
        head[0] = 0x03;
        head[1..10].copy_from_slice(b"ATARI7800");
        head[10..16].copy_from_slice(b"BALLBZ");
        head[54] = 0x01;
        rom
    }

    #[test]
    fn reads_header_fields() {
        let info = RomInfo::from_bytes(&rom_with_header()).expect("header expected");
        assert_eq!(info.title, "BALLBZ");
        assert_eq!(info.cart_type, 0x01);
    }

    #[test]
    fn wrong_magic_is_rejected() {
        let mut rom = rom_with_header();
        let n = rom.len();
        rom[n - 127..n - 118].copy_from_slice(b"XXXXXXXXX");
        assert!(RomInfo::from_bytes(&rom).is_none());
    }

    #[test]
    fn headerless_rom_is_accepted_without_info() {
        assert!(RomInfo::from_bytes(&vec![0u8; 0x1000]).is_none());
    }
}
