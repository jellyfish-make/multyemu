//! CHIP-8 virtual machine — complete reference implementation.
//!
//! This is the smallest full module in multyemu: every opcode, display,
//! keypad, timers and sound are implemented. Use it as the end-to-end
//! example of how an `emu_core::Emulator` module fits together.
//!
//! It follows the original COSMAC VIP behaviour, the one the classic
//! games (BRIX, Matopeli and friends) were written against:
//!
//! - sprites wrap around the screen edges instead of clipping
//! - `8XY6`/`8XYE` shift `VY` into `VX` (the source register wins)
//! - `FX55`/`FX65` leave `I` pointing after the last register
//!
//! Keypad mapping (standard emulator layout):
//!
//! ```text
//! keyboard    CHIP-8 keypad
//! 1 2 3 4  -> 1 2 3 C   (player 0: a, b, select, start)
//! Q W E R  -> 4 5 6 D   (player 0: up, down, left, right)
//! A S D F  -> 7 8 9 E   (player 1: a, b, select, start)
//! Z X C V  -> A 0 B F   (player 1: up, down, left, right)
//! ```

use emu_core::{Emulator, Frame, InputState};

pub const SCREEN_W: usize = 64;
pub const SCREEN_H: usize = 32;
const MEM: usize = 4096;
const PROGRAM: u16 = 0x200;
/// ~700 Hz / 60 Hz per frame.
const CYCLES_PER_FRAME: usize = 11;
const SAMPLES_PER_FRAME: usize = 48000 / 60;
const BEEP_HZ: usize = 440;

const FONT: [u8; 80] = [
    0xF0, 0x90, 0x90, 0x90, 0xF0, // 0
    0x20, 0x60, 0x20, 0x20, 0x70, // 1
    0xF0, 0x10, 0xF0, 0x80, 0xF0, // 2
    0xF0, 0x10, 0xF0, 0x10, 0xF0, // 3
    0x90, 0x90, 0xF0, 0x10, 0x10, // 4
    0xF0, 0x80, 0xF0, 0x10, 0xF0, // 5
    0xF0, 0x80, 0xF0, 0x90, 0xF0, // 6
    0xF0, 0x10, 0x20, 0x40, 0x40, // 7
    0xF0, 0x90, 0xF0, 0x90, 0xF0, // 8
    0xF0, 0x90, 0xF0, 0x10, 0xF0, // 9
    0xF0, 0x90, 0xF0, 0x90, 0x90, // A
    0xE0, 0x90, 0xE0, 0x90, 0xE0, // B
    0xF0, 0x80, 0x80, 0x80, 0xF0, // C
    0xE0, 0x90, 0x90, 0x90, 0xE0, // D
    0xF0, 0x80, 0xF0, 0x80, 0xF0, // E
    0xF0, 0x80, 0xF0, 0x80, 0x80, // F
];

pub struct Chip8 {
    mem: [u8; MEM],
    v: [u8; 16],
    i: u16,
    pc: u16,
    stack: Vec<u16>,
    delay: u8,
    sound: u8,
    display: [bool; SCREEN_W * SCREEN_H],
    keys: [bool; 16],
    rng: u32,
    /// FX0A: the register waiting for a key press.
    waiting_key: Option<usize>,
    /// Set when the CPU stopped on an instruction or address it cannot
    /// handle; reported through `Emulator::halted`.
    halted_for: Option<String>,
    frame: Frame,
    audio: Vec<f32>,
}

impl Chip8 {
    /// The 16-key keypad state, exposed for debug displays (HUD).
    pub fn keypad(&self) -> &[bool; 16] {
        &self.keys
    }

    pub fn new() -> Self {
        let mut mem = [0u8; MEM];
        mem[0x50..0x50 + FONT.len()].copy_from_slice(&FONT);
        let mut frame = Frame::new(SCREEN_W as u32, SCREEN_H as u32);
        for px in frame.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[16, 16, 24, 0xFF]);
        }
        Self {
            mem,
            v: [0; 16],
            i: 0,
            pc: PROGRAM,
            stack: Vec::new(),
            delay: 0,
            sound: 0,
            display: [false; SCREEN_W * SCREEN_H],
            keys: [false; 16],
            rng: 0x1234_5678,
            waiting_key: None,
            halted_for: None,
            frame,
            audio: Vec::new(),
        }
    }

    fn rand(&mut self) -> u8 {
        self.rng = self.rng.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.rng >> 16) as u8
    }

    fn push(&mut self, addr: u16) -> Result<(), String> {
        if self.stack.len() >= 16 {
            return Err("stack overflow".into());
        }
        self.stack.push(addr);
        Ok(())
    }

    fn first_key_down(&self) -> Option<usize> {
        self.keys.iter().position(|&down| down)
    }

    fn mem_read(&self, addr: u16) -> Result<u8, String> {
        self.mem
            .get(addr as usize)
            .copied()
            .ok_or_else(|| format!("memory read out of range at {addr:#06x}"))
    }

    /// Execute one instruction.
    fn step(&mut self) -> Result<(), String> {
        if let Some(reg) = self.waiting_key {
            match self.first_key_down() {
                Some(k) => {
                    self.v[reg] = k as u8;
                    self.waiting_key = None;
                }
                None => return Ok(()),
            }
        }

        let hi = self.mem_read(self.pc)?;
        let lo = self.mem_read(self.pc.wrapping_add(1))?;
        let op = u16::from_be_bytes([hi, lo]);
        self.pc = self.pc.wrapping_add(2);
        let (x, y, n) = ((op >> 8 & 0xF) as usize, (op >> 4 & 0xF) as usize, (op & 0xF) as usize);
        let nn = (op & 0xFF) as u8;
        let nnn = op & 0xFFF;

        match op {
            0x00E0 => self.display = [false; SCREEN_W * SCREEN_H],
            0x00EE => {
                self.pc = self.stack.pop().ok_or("stack underflow")?;
            }
            _ if op & 0xF000 == 0x1000 => self.pc = nnn,
            _ if op & 0xF000 == 0x2000 => {
                self.push(self.pc)?;
                self.pc = nnn;
            }
            _ if op & 0xF000 == 0x3000 => {
                if self.v[x] == nn {
                    self.pc = self.pc.wrapping_add(2);
                }
            }
            _ if op & 0xF000 == 0x4000 => {
                if self.v[x] != nn {
                    self.pc = self.pc.wrapping_add(2);
                }
            }
            _ if op & 0xF000 == 0x5000 => {
                if self.v[x] == self.v[y] {
                    self.pc = self.pc.wrapping_add(2);
                }
            }
            _ if op & 0xF000 == 0x6000 => self.v[x] = nn,
            _ if op & 0xF000 == 0x7000 => self.v[x] = self.v[x].wrapping_add(nn),
            _ if op & 0xF000 == 0x8000 => match n {
                0 => self.v[x] = self.v[y],
                1 => self.v[x] |= self.v[y],
                2 => self.v[x] &= self.v[y],
                3 => self.v[x] ^= self.v[y],
                4 => {
                    let sum = self.v[x] as u16 + self.v[y] as u16;
                    self.v[0xF] = (sum > 0xFF) as u8;
                    self.v[x] = sum as u8;
                }
                5 => {
                    let no_borrow = self.v[x] >= self.v[y];
                    self.v[x] = self.v[x].wrapping_sub(self.v[y]);
                    self.v[0xF] = no_borrow as u8;
                }
                6 => {
                    // Original COSMAC: VX = VY shifted right; VX is overwritten.
                    let lsb = self.v[y] & 1;
                    self.v[x] = self.v[y] >> 1;
                    self.v[0xF] = lsb;
                }
                7 => {
                    let no_borrow = self.v[y] >= self.v[x];
                    self.v[x] = self.v[y].wrapping_sub(self.v[x]);
                    self.v[0xF] = no_borrow as u8;
                }
                0xE => {
                    // Original COSMAC: VX = VY shifted left; VX is overwritten.
                    let msb = self.v[y] >> 7;
                    self.v[x] = self.v[y] << 1;
                    self.v[0xF] = msb;
                }
                _ => return Err(format!("unsupported opcode {op:#06x}")),
            },
            _ if op & 0xF000 == 0x9000 => {
                if self.v[x] != self.v[y] {
                    self.pc = self.pc.wrapping_add(2);
                }
            }
            _ if op & 0xF000 == 0xA000 => self.i = nnn,
            _ if op & 0xF000 == 0xB000 => self.pc = nnn + self.v[0] as u16,
            _ if op & 0xF000 == 0xC000 => self.v[x] = self.rand() & nn,
            _ if op & 0xF000 == 0xD000 => self.draw(x, y, n)?,
            _ if op & 0xF000 == 0xE000 => match nn {
                0x9E => {
                    if self.keys[x] {
                        self.pc = self.pc.wrapping_add(2);
                    }
                }
                0xA1 => {
                    if !self.keys[x] {
                        self.pc = self.pc.wrapping_add(2);
                    }
                }
                _ => return Err(format!("unsupported opcode {op:#06x}")),
            },
            _ if op & 0xF000 == 0xF000 => match nn {
                0x07 => self.v[x] = self.delay,
                0x0A => {
                    if let Some(k) = self.first_key_down() {
                        self.v[x] = k as u8;
                    } else {
                        self.waiting_key = Some(x);
                        self.pc = self.pc.wrapping_sub(2); // stay on FX0A
                    }
                }
                0x15 => self.delay = self.v[x],
                0x18 => self.sound = self.v[x],
                0x1E => self.i = self.i.wrapping_add(self.v[x] as u16),
                0x29 => self.i = 0x50 + (self.v[x] & 0xF) as u16 * 5,
                0x33 => {
                    let v = self.v[x];
                    let digits = [v / 100, v / 10 % 10, v % 10];
                    for (k, digit) in digits.iter().enumerate() {
                        let addr = self.i + k as u16;
                        let slot = self
                            .mem
                            .get_mut(addr as usize)
                            .ok_or_else(|| format!("memory write out of range at {addr:#06x}"))?;
                        *slot = *digit;
                    }
                }
                0x55 => {
                    for k in 0..=x {
                        let addr = self.i + k as u16;
                        let slot = self
                            .mem
                            .get_mut(addr as usize)
                            .ok_or_else(|| format!("memory write out of range at {addr:#06x}"))?;
                        *slot = self.v[k];
                    }
                    self.i += x as u16 + 1;
                }
                0x65 => {
                    for k in 0..=x {
                        let addr = self.i + k as u16;
                        let value = self.mem_read(addr)?;
                        self.v[k] = value;
                    }
                    self.i += x as u16 + 1;
                }
                _ => return Err(format!("unsupported opcode {op:#06x}")),
            },
            _ => return Err(format!("unsupported opcode {op:#06x}")),
        }
        Ok(())
    }

    fn draw(&mut self, x: usize, y: usize, n: usize) -> Result<(), String> {
        let vx = self.v[x] as usize % SCREEN_W;
        let vy = self.v[y] as usize % SCREEN_H;
        self.v[0xF] = 0;
        for row in 0..n {
            let sprite = self.mem_read(self.i + row as u16)?;
            for col in 0..8 {
                if sprite & (0x80 >> col) == 0 {
                    continue;
                }
                let px = (vx + col) % SCREEN_W;
                let py = (vy + row) % SCREEN_H;
                let idx = py * SCREEN_W + px;
                if self.display[idx] {
                    self.v[0xF] = 1;
                }
                self.display[idx] ^= true;
            }
        }
        Ok(())
    }

    fn refresh_frame(&mut self) {
        for (k, px) in self.frame.pixels.chunks_exact_mut(4).enumerate() {
            let on = self.display[k];
            px.copy_from_slice(if on { &[92, 219, 84, 0xFF] } else { &[16, 16, 24, 0xFF] });
        }
    }
}

impl Default for Chip8 {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for Chip8 {
    fn name(&self) -> &'static str {
        "CHIP-8"
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        if PROGRAM as usize + rom.len() > MEM {
            return Err(format!("ROM too large for CHIP-8: {} bytes", rom.len()));
        }
        self.reset();
        self.mem[PROGRAM as usize..PROGRAM as usize + rom.len()].copy_from_slice(rom);
        Ok(())
    }

    fn reset(&mut self) {
        self.pc = PROGRAM;
        self.i = 0;
        self.stack.clear();
        self.v = [0; 16];
        self.delay = 0;
        self.sound = 0;
        self.display = [false; SCREEN_W * SCREEN_H];
        self.waiting_key = None;
        self.halted_for = None;
    }

    fn run_frame(&mut self) {
        self.audio.clear();
        if self.halted_for.is_none() {
            for _ in 0..CYCLES_PER_FRAME {
                if let Err(e) = self.step() {
                    self.halted_for = Some(e);
                    break;
                }
            }
        }
        if self.delay > 0 {
            self.delay -= 1;
        }
        let beeping = self.sound > 0;
        if self.sound > 0 {
            self.sound -= 1;
        }
        for k in 0..SAMPLES_PER_FRAME {
            let on = beeping && (k * BEEP_HZ / 48000) % 2 == 0;
            self.audio.push(if on { 0.4 } else { 0.0 });
        }
        self.refresh_frame();
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn halted(&self) -> bool {
        self.halted_for.is_some()
    }

    fn audio_samples(&self) -> &[f32] {
        &self.audio
    }

    /// Player 0 maps to keypad rows 1-2, player 1 to rows 3-4.
    /// See the module docs for the keyboard layout.
    fn set_input(&mut self, player: usize, pad: &InputState) {
        let bits: [bool; 8] = [
            pad.a, pad.b, pad.select, pad.start, pad.up, pad.down, pad.left, pad.right,
        ];
        let keys = match player {
            // 1, 2, 3, C, 4, 5, 6, D
            0 => [0x1, 0x2, 0x3, 0xC, 0x4, 0x5, 0x6, 0xD],
            // 7, 8, 9, E, A, 0, B, F
            1 => [0x7, 0x8, 0x9, 0xE, 0xA, 0x0, 0xB, 0xF],
            _ => return,
        };
        for (k, down) in bits.iter().enumerate() {
            self.keys[keys[k]] = *down;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(rom: &[u8], steps: usize) -> Chip8 {
        let mut c = Chip8::new();
        c.load_rom(rom).unwrap();
        for _ in 0..steps {
            c.step().unwrap();
        }
        c
    }

    #[test]
    fn loads_and_resets() {
        let mut c = Chip8::new();
        assert!(c.load_rom(&[0x00, 0xE0]).is_ok());
        assert_eq!(c.name(), "CHIP-8");
        assert_eq!(c.pc, PROGRAM);
        c.run_frame();
        assert_eq!(c.frame().pixels.len(), SCREEN_W * SCREEN_H * 4);
    }

    #[test]
    fn rejects_oversized_rom() {
        let mut c = Chip8::new();
        assert!(c.load_rom(&vec![0; MEM]).is_err());
    }

    #[test]
    fn add_and_carry_flag() {
        let c = run(&[0x60, 0xFE, 0x61, 0x03, 0x80, 0x14, 0x00, 0x00], 3);
        assert_eq!(c.v[0], 0x01);
        assert_eq!(c.v[0xF], 1);
    }

    #[test]
    fn sub_no_borrow_sets_flag() {
        let c = run(&[0x60, 0x05, 0x61, 0x03, 0x80, 0x15, 0x00, 0x00], 3);
        assert_eq!(c.v[0], 2);
        assert_eq!(c.v[0xF], 1);
    }

    #[test]
    fn jump_and_calls() {
        let rom = [0x22, 0x04, 0x12, 0x08, 0x00, 0xEE, 0x00, 0x00];
        let c = run(&rom, 2);
        assert_eq!(c.pc, 0x202);
        assert!(c.stack.is_empty());
    }

    #[test]
    fn skip_instructions() {
        // SE V0, 5 with V0=5: skips the next instruction
        let c = run(&[0x60, 0x05, 0x30, 0x05, 0x00, 0x00], 2);
        assert_eq!(c.pc, 0x206);
        // SNE V0, 9 with V0=5: skips the next instruction
        let c = run(&[0x60, 0x05, 0x40, 0x09, 0x00, 0x00], 2);
        assert_eq!(c.pc, 0x206);
        // SE V0, 9 with V0=5: no skip
        let c = run(&[0x60, 0x05, 0x30, 0x09, 0x00, 0x00], 2);
        assert_eq!(c.pc, 0x204);
    }

    #[test]
    fn draw_sprite_and_collision() {
        // A204: I = $204; D011: draw 1 row from $204; $204 holds 0xF0
        let rom = [0xA2, 0x04, 0xD0, 0x11, 0xF0, 0x00, 0x00, 0x00];
        let mut c = run(&rom, 2);
        assert!(c.display[0]);
        assert_eq!(c.v[0xF], 0);
        c.pc = 0x202;
        c.step().unwrap();
        assert_eq!(c.v[0xF], 1);
        assert!(!c.display[0]);
    }

    #[test]
    fn bcd_conversion() {
        let c = run(&[0x60, 123, 0xA4, 0x00, 0xF0, 0x33, 0x00, 0x00], 3);
        assert_eq!(c.mem[0x400], 1);
        assert_eq!(c.mem[0x401], 2);
        assert_eq!(c.mem[0x402], 3);
    }

    #[test]
    fn font_address() {
        let c = run(&[0x65, 0x0A, 0xF5, 0x29, 0x00, 0x00], 2);
        assert_eq!(c.i, 0x50 + 10 * 5);
    }

    #[test]
    fn timers_tick_and_beep() {
        let mut c = Chip8::new();
        c.load_rom(&[0x60, 0x03, 0xF0, 0x15, 0xF0, 0x18, 0x12, 0x00]).unwrap();
        c.run_frame();
        assert_eq!(c.delay, 2);
        assert_eq!(c.sound, 2);
        assert!(c.audio_samples().iter().any(|&s| s != 0.0));
        // Park the CPU on a self-loop so the timers just tick down.
        c.mem[0x206] = 0x12;
        c.mem[0x207] = 0x06;
        c.pc = 0x206;
        c.run_frame();
        assert_eq!(c.delay, 1);
        assert_eq!(c.sound, 1);
        c.run_frame();
        assert_eq!(c.delay, 0);
        assert_eq!(c.sound, 0);
        c.run_frame();
        assert!(c.audio_samples().iter().all(|&s| s == 0.0));
    }

    #[test]
    fn keypad_mapping_player0() {
        let mut c = Chip8::new();
        c.set_input(0, &InputState { a: true, start: true, ..Default::default() });
        assert!(c.keys[0x1]);
        assert!(c.keys[0xC]);
        assert!(!c.keys[0x2]);
    }

    #[test]
    fn keypad_mapping_player1() {
        let mut c = Chip8::new();
        c.set_input(1, &InputState { up: true, right: true, ..Default::default() });
        assert!(c.keys[0xA]);
        assert!(c.keys[0xF]);
    }

    #[test]
    fn wait_key_blocks_until_pressed() {
        let mut c = Chip8::new();
        c.load_rom(&[0xF0, 0x0A, 0x00, 0x00]).unwrap();
        c.step().unwrap();
        assert_eq!(c.pc, 0x200);
        c.set_input(0, &InputState { b: true, ..Default::default() });
        c.step().unwrap();
        assert_eq!(c.v[0], 2);
        assert_eq!(c.pc, 0x202);
    }

    #[test]
    fn draw_wraps_around_screen_edges() {
        // Draw an 8-wide sprite starting at x=60: it must wrap and light
        // pixels 60, 61, 62, 63 and 0, 1, 2, 3 on the same row.
        let rom = [0x60, 60, 0x61, 0, 0xA2, 0x0A, 0xD0, 0x11, 0x12, 0x00, 0xFF, 0x00];
        let c = run(&rom, 4);
        for px in [60, 61, 62, 63, 0, 1, 2, 3] {
            assert!(c.display[px], "pixel {px} should be lit by wrapping");
        }
        assert!(!c.display[4]);

        // Same for the vertical edge: 2-row sprite at y=31 with two 0xFF
        // rows lights row 31 and wraps to row 0.
        let rom = [0x60, 0, 0x61, 31, 0xA2, 0x0A, 0xD0, 0x12, 0x12, 0x00, 0xFF, 0xFF];
        let c = run(&rom, 4);
        assert!(c.display[31 * SCREEN_W]);
        assert!(c.display[0]);
    }

    #[test]
    fn shift_uses_vy_original_behaviour() {
        // 8XY6: VX = VY >> 1, VF = old bit 0 of VY. V2=0x11, V3=0x10.
        let c = run(&[0x62, 0x11, 0x63, 0x10, 0x82, 0x36, 0x00, 0x00], 3);
        assert_eq!(c.v[2], 0x08);
        assert_eq!(c.v[0xF], 0);
        // 8XYE: VX = VY << 1, VF = old bit 7 of VY. V2=0, V3=0x85.
        let c = run(&[0x63, 0x85, 0x82, 0x3E, 0x00, 0x00], 2);
        assert_eq!(c.v[2], 0x0A);
        assert_eq!(c.v[0xF], 1);
    }

    #[test]
    fn halt_is_visible_and_resettable() {
        let mut c = Chip8::new();
        c.load_rom(&[0x00, 0x00, 0x12, 0x00]).unwrap();
        c.run_frame();
        assert!(c.halted(), "opcode 0x0000 must stop the CPU visibly");
        let pc_before = c.pc;
        c.run_frame();
        assert_eq!(c.pc, pc_before, "a halted CPU must not keep running");
        c.reset();
        assert!(!c.halted());
        assert_eq!(c.pc, PROGRAM);
    }

    #[test]
    fn out_of_range_addresses_stop_without_panicking() {
        // Jump to 0xFFF: the next fetch needs 0x1000, past the end of
        // memory. Must halt, not crash.
        let mut c = Chip8::new();
        c.load_rom(&[0x1F, 0xFF, 0x12, 0x00]).unwrap();
        c.run_frame();
        assert!(c.halted());

        // FX55 with I at the very end of memory: must halt, not crash.
        let mut c = Chip8::new();
        c.load_rom(&[0xAF, 0xFF, 0xF2, 0x55, 0x12, 0x00]).unwrap();
        c.run_frame();
        assert!(c.halted());
    }
}
