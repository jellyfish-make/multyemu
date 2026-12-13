//! MARIA and RIOT chip stubs for the Atari 7800.
//!
//! MARIA is the display processor (display lists in RAM, DMA-driven
//! sprites), RIOT provides 4 KB of RAM, the TIA-compatible I/O and timer.
//! Both are structure placeholders: the real behaviour arrives with the
//! CPU and video layers.

#[derive(Debug, Clone)]
pub struct Maria {
    /// Display list base address (register DPC of MARIA).
    pub dpc: u16,
    /// Palette registers.
    pub palette: [[u8; 3]; 16],
}

impl Maria {
    pub fn new() -> Self {
        Self {
            dpc: 0,
            palette: [[0; 3]; 16],
        }
    }
}

impl Default for Maria {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
pub struct Riot {
    /// 4 KB of system RAM.
    pub ram: Vec<u8>,
    /// Timer counter (TIA-style interval timer).
    pub timer: u8,
}

impl Riot {
    pub fn new() -> Self {
        Self {
            ram: vec![0; 0x1000],
            timer: 0,
        }
    }
}

impl Default for Riot {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riot_has_4k_ram() {
        assert_eq!(Riot::new().ram.len(), 0x1000);
    }

    #[test]
    fn maria_starts_with_empty_display_list() {
        assert_eq!(Maria::new().dpc, 0);
    }
}
