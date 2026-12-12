//! TIA (video) and RIOT (RAM/timer/IO) chip stubs.

/// Television Interface Adaptor: display and sound registers ($00-$2F).
#[derive(Debug, Clone, Copy, Default)]
pub struct Tia {
    pub regs: [u8; 0x20],
}

impl Tia {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn write(&mut self, addr: u16, val: u8) {
        self.regs[(addr & 0x1F) as usize] = val;
    }

    pub fn reset(&mut self) {
        self.regs = [0; 0x20];
    }
}

/// RAM-I/O-Timer: 128 bytes of RAM, input ports and the interval timer.
#[derive(Debug, Clone, Copy)]
pub struct Riot {
    pub ram: [u8; 128],
    pub timer: u8,
    pub timer_interval: u8,
    pub swcha: u8,
}

impl Riot {
    pub fn new() -> Self {
        Self {
            ram: [0; 128],
            timer: 0,
            timer_interval: 0,
            swcha: 0,
        }
    }

    pub fn reset(&mut self) {
        self.ram = [0; 128];
        self.timer = 0;
        self.timer_interval = 0;
        self.swcha = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tia_stores_register_writes() {
        let mut tia = Tia::new();
        tia.write(0x08, 0x42); // COLUP0
        assert_eq!(tia.regs[0x08], 0x42);
    }

    #[test]
    fn riot_resets() {
        let mut riot = Riot::new();
        riot.ram[3] = 0xFF;
        riot.reset();
        assert_eq!(riot.ram[3], 0);
    }
}
