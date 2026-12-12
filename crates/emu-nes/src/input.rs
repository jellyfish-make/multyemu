//! Standard NES controller (shift register on $4016/$4017).

use emu_core::InputState;

#[derive(Debug, Clone, Copy, Default)]
pub struct Controller {
    state: InputState,
    shift: u8,
    strobe: bool,
}

impl Controller {
    pub fn write_strobe(&mut self, val: u8) {
        self.strobe = val & 0x01 != 0;
        if self.strobe {
            self.shift = Self::pack(self.state);
        }
    }

    /// Returns the current button bit (0 or 1) and advances the shift
    /// register when strobing is off.
    pub fn read(&mut self) -> u8 {
        if self.strobe {
            self.state.a as u8
        } else {
            let bit = self.shift & 0x01;
            self.shift = 0x80 | (self.shift >> 1);
            bit
        }
    }

    pub fn set_state(&mut self, pad: &InputState) {
        self.state = *pad;
        if self.strobe {
            self.shift = Self::pack(self.state);
        }
    }

    /// Button order on the wire: A, B, Select, Start, Up, Down, Left, Right.
    fn pack(s: InputState) -> u8 {
        let mut v = 0u8;
        if s.a { v |= 0x01; }
        if s.b { v |= 0x02; }
        if s.select { v |= 0x04; }
        if s.start { v |= 0x08; }
        if s.up { v |= 0x10; }
        if s.down { v |= 0x20; }
        if s.left { v |= 0x40; }
        if s.right { v |= 0x80; }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifts_buttons_in_order() {
        let mut c = Controller::default();
        c.set_state(&InputState {
            a: true,
            right: true,
            ..Default::default()
        });
        c.write_strobe(1);
        c.write_strobe(0);
        let bits: Vec<u8> = (0..8).map(|_| c.read()).collect();
        assert_eq!(bits, vec![1, 0, 0, 0, 0, 0, 0, 1]);
    }

    #[test]
    fn strobe_holds_first_button() {
        let mut c = Controller::default();
        c.set_state(&InputState { a: true, ..Default::default() });
        c.write_strobe(1);
        assert_eq!(c.read(), 1);
        assert_eq!(c.read(), 1);
    }
}
