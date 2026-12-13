//! HuCard / CD-ROM² header detection.
//!
//! The PC Engine has no strict magic number: the card header at $0036 holds
//! a 24-byte ASCII title followed by maker and date fields. We accept a ROM
//! when those bytes decode as printable ASCII, and keep the title for the
//! library browser of the future.

pub struct RomInfo {
    pub title: String,
}

fn printable(b: u8) -> bool {
    (0x20..=0x7E).contains(&b)
}

impl RomInfo {
    pub fn from_bytes(rom: &[u8]) -> Option<RomInfo> {
        let head = rom.get(0x36..0x36 + 24)?;
        if head.iter().any(|&b| printable(b))
            && head
                .iter()
                .all(|&b| printable(b) || b == 0 || b == b' ')
        {
            Some(RomInfo {
                title: String::from_utf8_lossy(head)
                    .trim_end_matches(['\0', ' '])
                    .to_string(),
            })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_title_from_header() {
        let mut rom = vec![0u8; 0x8000];
        rom[0x36..0x3C].copy_from_slice(b"BOMBER");
        let info = RomInfo::from_bytes(&rom).expect("header expected");
        assert_eq!(info.title, "BOMBER");
    }

    #[test]
    fn headerless_rom_is_accepted_without_info() {
        assert!(RomInfo::from_bytes(&vec![0u8; 0x1000]).is_none());
    }
}
