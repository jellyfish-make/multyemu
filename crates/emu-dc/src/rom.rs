//! Dreamcast disc header (IP.BIN) parsing.
//!
//! Every Dreamcast disc starts with the IP.BIN sector at offset 0: the
//! magic string, region symbols, product info, boot file and title. Only
//! raw images with IP.BIN at offset 0 load for now; GDI/CDI/CHD container
//! parsing is a later layer (see docs/ROADMAP.md).

use std::fmt;

#[derive(Debug)]
pub enum DiscError {
    TooSmall { got: usize },
    NoIpBin,
}

impl fmt::Display for DiscError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DiscError::TooSmall { got } => {
                write!(f, "image too small for an IP.BIN header, got {got} bytes")
            }
            DiscError::NoIpBin => write!(
                f,
                "no IP.BIN header at offset 0 (GDI/CDI/CHD containers are not supported yet)"
            ),
        }
    }
}

const MAGIC: &[u8; 16] = b"SEGA SEGAKATANA ";

pub struct DiscInfo {
    pub regions: String,
    pub product_number: String,
    pub version: String,
    pub release_date: String,
    pub boot_file: String,
    pub product_name: String,
    pub maker_name: String,
}

fn trim_padding(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_matches(|c| c == '\0' || c == ' ')
        .to_owned()
}

impl DiscInfo {
    pub fn from_bytes(image: &[u8]) -> Result<Self, DiscError> {
        if image.len() < 0x110 {
            return Err(DiscError::TooSmall { got: image.len() });
        }
        if &image[0x00..0x10] != MAGIC {
            return Err(DiscError::NoIpBin);
        }
        Ok(Self {
            regions: trim_padding(&image[0x30..0x40]),
            product_number: trim_padding(&image[0x50..0x5A]),
            version: trim_padding(&image[0x5A..0x60]),
            release_date: trim_padding(&image[0x60..0x68]),
            boot_file: trim_padding(&image[0x70..0x80]),
            product_name: trim_padding(&image[0x80..0x100]),
            maker_name: trim_padding(&image[0x100..0x110]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip_bin() -> Vec<u8> {
        let mut img = vec![b' '; 0x200];
        img[0x00..0x10].copy_from_slice(MAGIC);
        img[0x30..0x33].copy_from_slice(b"JUE");
        img[0x50..0x5A].copy_from_slice(b"T1234M    ");
        img[0x5A..0x60].copy_from_slice(b"V1.000");
        img[0x60..0x68].copy_from_slice(b"19990909");
        img[0x70..0x80].copy_from_slice(b"1ST_READ.BIN    ");
        img[0x80..0x88].copy_from_slice(b"TESTGAME");
        img[0x100..0x105].copy_from_slice(b"MAKER");
        img
    }

    #[test]
    fn parses_ip_bin() {
        let info = DiscInfo::from_bytes(&ip_bin()).unwrap();
        assert_eq!(info.regions, "JUE");
        assert_eq!(info.product_number, "T1234M");
        assert_eq!(info.version, "V1.000");
        assert_eq!(info.release_date, "19990909");
        assert_eq!(info.boot_file, "1ST_READ.BIN");
        assert_eq!(info.product_name, "TESTGAME");
        assert_eq!(info.maker_name, "MAKER");
    }

    #[test]
    fn rejects_without_magic() {
        let mut img = ip_bin();
        img[0..16].copy_from_slice(b"NOTTHEMAGICSTRNG");
        assert!(matches!(DiscInfo::from_bytes(&img), Err(DiscError::NoIpBin)));
    }

    #[test]
    fn rejects_gdi_text_files() {
        let gdi = b"3\ntrack01.bin 0 0\ntext...";
        assert!(matches!(
            DiscInfo::from_bytes(gdi),
            Err(DiscError::TooSmall { .. }) | Err(DiscError::NoIpBin)
        ));
    }

    #[test]
    fn rejects_tiny_image() {
        assert!(matches!(
            DiscInfo::from_bytes(&[0u8; 16]),
            Err(DiscError::TooSmall { .. })
        ));
    }
}
