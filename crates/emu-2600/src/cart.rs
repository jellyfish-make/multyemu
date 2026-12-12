//! Atari 2600 ROM bank-scheme detection.
//!
//! Classic 2600 carts come in a handful of sizes: 2K and 4K unbanked, and
//! F8/F6/F4 bank-switched (4KB banks switched by hotspots $1FF8/$1FF9,
//! $1FF6..$1FF9, $1FF4..$1FFB). Larger or padded dumps are rejected for
//! now with a clear message.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    /// 2KB, mirrored twice.
    K2,
    /// 4KB, no banking.
    K4,
    /// 8KB, banks of 4KB switched at $1FF8/$1FF9.
    F8,
    /// 16KB, banks of 4KB switched at $1FF6..$1FF9.
    F6,
    /// 32KB, banks of 4KB switched at $1FF4..$1FFB.
    F4,
}

#[derive(Debug)]
pub enum RomError {
    UnknownSize { got: usize },
}

impl fmt::Display for RomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RomError::UnknownSize { got } => write!(
                f,
                "unknown 2600 ROM size {got} bytes (supported: 2048, 4096, 8192, 16384, 32768)"
            ),
        }
    }
}

pub struct Cartridge {
    pub scheme: Scheme,
    pub rom: Vec<u8>,
}

impl Cartridge {
    pub fn from_bytes(rom: &[u8]) -> Result<Self, RomError> {
        let scheme = match rom.len() {
            2048 => Scheme::K2,
            4096 => Scheme::K4,
            8192 => Scheme::F8,
            16384 => Scheme::F6,
            32768 => Scheme::F4,
            got => return Err(RomError::UnknownSize { got }),
        };
        Ok(Self {
            scheme,
            rom: rom.to_vec(),
        })
    }

    /// Number of switchable 4KB banks (1 for unbanked sizes).
    pub fn bank_count(&self) -> usize {
        match self.scheme {
            Scheme::K2 | Scheme::K4 => 1,
            Scheme::F8 => 2,
            Scheme::F6 => 4,
            Scheme::F4 => 8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_all_classic_schemes() {
        assert_eq!(Cartridge::from_bytes(&vec![0; 2048]).unwrap().scheme, Scheme::K2);
        assert_eq!(Cartridge::from_bytes(&vec![0; 4096]).unwrap().scheme, Scheme::K4);
        assert_eq!(Cartridge::from_bytes(&vec![0; 8192]).unwrap().scheme, Scheme::F8);
        assert_eq!(Cartridge::from_bytes(&vec![0; 16384]).unwrap().scheme, Scheme::F6);
        assert_eq!(Cartridge::from_bytes(&vec![0; 32768]).unwrap().scheme, Scheme::F4);
    }

    #[test]
    fn bank_counts() {
        assert_eq!(Cartridge::from_bytes(&vec![0; 4096]).unwrap().bank_count(), 1);
        assert_eq!(Cartridge::from_bytes(&vec![0; 8192]).unwrap().bank_count(), 2);
        assert_eq!(Cartridge::from_bytes(&vec![0; 16384]).unwrap().bank_count(), 4);
        assert_eq!(Cartridge::from_bytes(&vec![0; 32768]).unwrap().bank_count(), 8);
    }

    #[test]
    fn rejects_unknown_size() {
        assert!(matches!(
            Cartridge::from_bytes(&vec![0; 12345]),
            Err(RomError::UnknownSize { got: 12345 })
        ));
    }
}
