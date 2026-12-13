//! Debug HUD painted onto the frame the front-end shows.
//!
//! Shapes only, no fonts: the meaning comes from position, documented in
//! the README. Three widgets:
//!
//! - **CHIP-8 keypad** (4x4 grid, bottom-left): the 16 keys of the real
//!   keypad lighting up when the core receives them — the layout matches
//!   `1 2 3 C / 4 5 6 D / 7 8 9 E / A 0 B F`
//! - **Generic pad** (bottom-left, one widget per player): a d-pad cross
//!   with the A/B buttons and the select/start dashes beside it
//! - **Halt border**: a red frame around the screen when the core stopped
//!   on an instruction it cannot execute yet

use emu_core::InputState;

const LIT: [u8; 3] = [230, 230, 230];
const LIT_P1: [u8; 3] = [140, 140, 160];
const DIM: [u8; 3] = [45, 45, 60];
const HALT: [u8; 3] = [200, 50, 50];

fn set_px(buf: &mut [u8], w: u32, h: u32, x: u32, y: u32, c: [u8; 3]) {
    if x < w && y < h {
        let i = ((y * w + x) * 4) as usize;
        buf[i..i + 3].copy_from_slice(&c);
        buf[i + 3] = 0xFF;
    }
}

fn rect(buf: &mut [u8], w: u32, h: u32, x: u32, y: u32, s: u32, c: [u8; 3]) {
    for dy in 0..s {
        for dx in 0..s {
            set_px(buf, w, h, x + dx, y + dy, c);
        }
    }
}

fn border(buf: &mut [u8], w: u32, h: u32, c: [u8; 3]) {
    for x in 0..w {
        set_px(buf, w, h, x, 0, c);
        set_px(buf, w, h, x, h - 1, c);
    }
    for y in 0..h {
        set_px(buf, w, h, 0, y, c);
        set_px(buf, w, h, w - 1, y, c);
    }
}

/// The CHIP-8 keypad state as the core derives it from the two pads.
/// Kept in sync with `emu-chip8::Chip8::set_input` (a test guards it).
pub fn chip8_keypad(pads: &[InputState; 2]) -> [bool; 16] {
    let p0 = [
        pads[0].a, pads[0].b, pads[0].select, pads[0].start,
        pads[0].up, pads[0].down, pads[0].left, pads[0].right,
    ];
    let p1 = [
        pads[1].a, pads[1].b, pads[1].select, pads[1].start,
        pads[1].up, pads[1].down, pads[1].left, pads[1].right,
    ];
    let map0 = [0x1, 0x2, 0x3, 0xC, 0x4, 0x5, 0x6, 0xD];
    let map1 = [0x7, 0x8, 0x9, 0xE, 0xA, 0x0, 0xB, 0xF];
    let mut keys = [false; 16];
    for (k, &down) in p0.iter().enumerate() {
        keys[map0[k]] = down;
    }
    for (k, &down) in p1.iter().enumerate() {
        keys[map1[k]] = down;
    }
    keys
}

fn draw_keypad(buf: &mut [u8], w: u32, h: u32, keys: &[bool; 16]) {
    // 4x4 grid of 2x2 cells with 1px gaps, bottom-left with 1px margin.
    let cell = 2;
    let step = 3;
    let ox = 1;
    let oy = h.saturating_sub(11 + 1);
    for row in 0..4u32 {
        for col in 0..4u32 {
            let key = (row * 4 + col) as usize;
            let c = if keys[key] { LIT } else { DIM };
            rect(buf, w, h, ox + col * step, oy + row * step, cell, c);
        }
    }
}

fn draw_pad(buf: &mut [u8], w: u32, h: u32, ox: u32, pad: &InputState, lit: [u8; 3]) {
    // D-pad cross: up/left/center/down/right, 2x2 cells each.
    let oy = h.saturating_sub(7);
    rect(buf, w, h, ox + 2, oy, 2, if pad.up { lit } else { DIM });
    rect(buf, w, h, ox, oy + 2, 2, if pad.left { lit } else { DIM });
    rect(buf, w, h, ox + 2, oy + 2, 2, DIM);
    rect(buf, w, h, ox + 4, oy + 2, 2, if pad.right { lit } else { DIM });
    rect(buf, w, h, ox + 2, oy + 4, 2, if pad.down { lit } else { DIM });
    // A and B beside the cross, select and start below them.
    rect(buf, w, h, ox + 7, oy, 2, if pad.a { lit } else { DIM });
    rect(buf, w, h, ox + 9, oy, 2, if pad.b { lit } else { DIM });
    rect(buf, w, h, ox + 7, oy + 4, 2, if pad.select { lit } else { DIM });
    rect(buf, w, h, ox + 9, oy + 4, 2, if pad.start { lit } else { DIM });
}

/// Paint the HUD onto `buf` (the frame buffer, RGBA8, `w`x`h`).
pub fn draw(buf: &mut [u8], w: u32, h: u32, pads: &[InputState; 2], chip8: bool, halted: bool) {
    if chip8 {
        draw_keypad(buf, w, h, &chip8_keypad(pads));
    } else {
        draw_pad(buf, w, h, 1, &pads[0], LIT);
        draw_pad(buf, w, h, 13, &pads[1], LIT_P1);
    }
    if halted {
        border(buf, w, h, HALT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use emu_core::Emulator;

    fn buf(w: u32, h: u32) -> Vec<u8> {
        vec![0; (w * h * 4) as usize]
    }

    #[test]
    fn keypad_derivation_matches_core() {
        // Drift guard: the HUD derivation and emu-chip8's set_input must
        // always agree, or the debug display lies.
        let pads = [InputState { up: true, a: true, ..Default::default() }, InputState {
            b: true,
            start: true,
            ..Default::default()
        }];
        let hud_keys = chip8_keypad(&pads);
        let mut core = emu_chip8::Chip8::new();
        core.set_input(0, &pads[0]);
        core.set_input(1, &pads[1]);
        assert_eq!(&hud_keys, core.keypad());
        // Player 0: up -> key 4, a -> key 1. Player 1: b -> key 8.
        assert!(hud_keys[0x4] && hud_keys[0x1] && hud_keys[0x8]);
        assert!(!hud_keys[0x5]);
    }

    #[test]
    fn keypad_lights_pressed_keys() {
        let mut b = buf(64, 32);
        let keys = [false; 16];
        draw_keypad(&mut b, 64, 32, &keys);
        let key1 = ((32 - 12) * 64 + (1 + 3)) * 4;
        assert_eq!(b[key1], DIM[0]);
        let mut keys = [false; 16];
        keys[0x1] = true;
        draw_keypad(&mut b, 64, 32, &keys);
        assert_eq!(b[key1], LIT[0]);
    }

    #[test]
    fn halt_draws_red_border() {
        let mut b = buf(64, 32);
        draw(&mut b, 64, 32, &[InputState::default(); 2], false, true);
        assert_eq!(b[0], HALT[0]);
        let last = ((32 * 64) - 1) * 4;
        assert_eq!(b[last], HALT[0]);
    }
}
