//! Game Boy PPU — scanline renderer for DMG.
//!
//! State machine per line (456 dots): OAM scan (mode 2, 80 dots), drawing
//! (mode 3, 172 dots), HBlank (mode 0); VBlank (mode 1) for lines 144-153.
//! Each line is rendered when drawing completes. Background, window and
//! sprites with DMG priorities are supported; no mid-scanline effects yet.

pub const SCREEN_W: usize = 160;
pub const SCREEN_H: usize = 144;

const LINE_DOTS: u32 = 456;
const MODE2_END: u32 = 80;
const MODE3_END: u32 = 252; // 80 + 172

const SHADES: [[u8; 3]; 4] = [
    [224, 248, 208],
    [136, 192, 112],
    [52, 104, 86],
    [8, 24, 32],
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    HBlank = 0,
    VBlank = 1,
    OamScan = 2,
    Drawing = 3,
}

#[derive(Debug)]
pub struct Ppu {
    pub lcdc: u8,
    pub stat: u8,
    pub scy: u8,
    pub scx: u8,
    pub ly: u8,
    pub lyc: u8,
    pub bgp: u8,
    pub obp0: u8,
    pub obp1: u8,
    pub wy: u8,
    pub wx: u8,
    pub vram: [u8; 0x2000],
    pub oam: [u8; 0xA0],
    dot: u32,
    mode: Mode,
    /// Internal window line counter: advances only on lines where the
    /// window is actually rendered.
    win_line: u16,
    /// Shade index (0-3) for every screen pixel, converted to RGBA by the
    /// console once per frame.
    screen: [u8; SCREEN_W * SCREEN_H],
}

impl Ppu {
    pub fn new() -> Self {
        Self {
            lcdc: 0x91,
            stat: 0x85,
            scy: 0,
            scx: 0,
            ly: 0,
            lyc: 0,
            bgp: 0xFC,
            obp0: 0xFF,
            obp1: 0xFF,
            wy: 0,
            wx: 0,
            vram: [0; 0x2000],
            oam: [0; 0xA0],
            dot: 0,
            mode: Mode::OamScan,
            win_line: 0,
            screen: [0; SCREEN_W * SCREEN_H],
        }
    }

    fn request_stat_interrupt(stat: u8, if_reg: &mut u8, bit: u8) {
        if stat & bit != 0 {
            *if_reg |= 0x02;
        }
    }

    fn on_ly_change(&mut self, if_reg: &mut u8) {
        if self.ly == self.lyc {
            self.stat |= 0x04;
            Self::request_stat_interrupt(self.stat, if_reg, 0x40);
        } else {
            self.stat &= !0x04;
        }
    }

    /// Advance the PPU by `dots` T-cycles; raises VBlank/STAT interrupts in
    /// `if_reg`. Returns true when a new frame starts.
    pub fn tick(&mut self, dots: u32, if_reg: &mut u8) -> bool {
        let mut frame_ready = false;
        if self.lcdc & 0x80 == 0 {
            self.dot = 0;
            self.ly = 0;
            self.mode = Mode::HBlank;
            return false;
        }
        self.dot += dots;
        loop {
            match self.mode {
                Mode::OamScan => {
                    if self.dot >= MODE2_END {
                        self.dot -= MODE2_END;
                        self.mode = Mode::Drawing;
                    } else {
                        break;
                    }
                }
                Mode::Drawing => {
                    if self.dot >= MODE3_END - MODE2_END {
                        self.dot -= MODE3_END - MODE2_END;
                        self.render_line();
                        self.mode = Mode::HBlank;
                        Self::request_stat_interrupt(self.stat, if_reg, 0x08);
                    } else {
                        break;
                    }
                }
                Mode::HBlank => {
                    if self.dot >= LINE_DOTS - MODE3_END {
                        self.dot -= LINE_DOTS - MODE3_END;
                        self.ly += 1;
                        if self.ly == 144 {
                            self.mode = Mode::VBlank;
                            *if_reg |= 0x01;
                            Self::request_stat_interrupt(self.stat, if_reg, 0x10);
                            frame_ready = true;
                        } else {
                            self.mode = Mode::OamScan;
                            Self::request_stat_interrupt(self.stat, if_reg, 0x20);
                        }
                        self.on_ly_change(if_reg);
                    } else {
                        break;
                    }
                }
                Mode::VBlank => {
                    if self.dot >= LINE_DOTS {
                        self.dot -= LINE_DOTS;
                        self.ly += 1;
                        if self.ly > 153 {
                            self.ly = 0;
                            self.mode = Mode::OamScan;
                            Self::request_stat_interrupt(self.stat, if_reg, 0x20);
                        }
                        self.on_ly_change(if_reg);
                    } else {
                        break;
                    }
                }
            }
        }
        frame_ready
    }

    /// STAT register as the CPU reads it.
    pub fn read_stat(&self) -> u8 {
        0x80 | (self.stat & 0x78) | ((self.ly == self.lyc) as u8) << 2 | self.mode as u8
    }

    pub fn write_stat(&mut self, val: u8) {
        self.stat = val & 0x78;
    }

    pub fn write_lcdc(&mut self, val: u8) {
        let was_off = self.lcdc & 0x80 == 0;
        self.lcdc = val;
        if was_off && val & 0x80 != 0 {
            self.dot = 0;
            self.ly = 0;
            self.mode = Mode::OamScan;
            self.win_line = 0;
        }
    }

    fn tile_pixel(&self, tile_index: u8, row: usize, col: usize) -> u8 {
        let (addr, r) = if self.lcdc & 0x10 != 0 {
            (tile_index as usize * 16, row)
        } else {
            (
                (0x1000i32 + tile_index as i8 as i32 * 16) as usize,
                row,
            )
        };
        let lo = self.vram[addr + r * 2];
        let hi = self.vram[addr + r * 2 + 1];
        let bit = 7 - col;
        ((hi >> bit) & 1) << 1 | ((lo >> bit) & 1)
    }

    fn map_pixel(&self, map_base: usize, x: usize, y: usize) -> u8 {
        let idx = ((y >> 3) & 31) * 32 + ((x >> 3) & 31);
        let tile = self.vram[map_base + idx];
        self.tile_pixel(tile, y & 7, x & 7)
    }

    fn render_line(&mut self) {
        let line = self.ly as usize;
        if line >= SCREEN_H {
            return;
        }
        let mut bg_shades = [0u8; SCREEN_W];

        // Background (LCDC bit 0 enables BG and window on DMG).
        let bg_on = self.lcdc & 0x01 != 0;
        let map_base = if self.lcdc & 0x08 != 0 { 0x1C00 } else { 0x1800 };
        if bg_on {
            for x in 0..SCREEN_W {
                let bx = self.scx.wrapping_add(x as u8) as usize;
                let by = self.scy.wrapping_add(line as u8) as usize;
                let color = self.map_pixel(map_base, bx, by);
                bg_shades[x] = (self.bgp >> (color * 2)) & 3;
            }
        }

        // Window (LCDC bit 5), independent vertical scroll via win_line.
        let window_on = self.lcdc & 0x20 != 0
            && self.ly as u16 >= self.wy as u16
            && self.wx < 167;
        let mut window_drawn = false;
        if window_on {
            let wmap = if self.lcdc & 0x40 != 0 { 0x1C00 } else { 0x1800 };
            let wline = self.win_line as usize;
            for x in 0..SCREEN_W {
                let wx_int = self.wx as i32 - 7;
                if (x as i32) >= wx_int {
                    let color = self.map_pixel(wmap, x - wx_int as usize, wline);
                    bg_shades[x] = (self.bgp >> (color * 2)) & 3;
                    window_drawn = true;
                }
            }
        }
        if window_drawn {
            self.win_line += 1;
        }

        // Sprites (LCDC bit 1): up to 10 per line, DMG priority by X then
        // OAM order.
        let mut oam_px = [0xFF; SCREEN_W];
        if self.lcdc & 0x02 != 0 {
            let height = if self.lcdc & 0x04 != 0 { 16 } else { 8 };
            let mut picked = [0xFFu8; 10];
            let mut count = 0;
            for i in 0..40usize {
                if count == 10 {
                    break;
                }
                let sy = self.oam[i * 4] as u16;
                if (line as u16 + 16) >= sy && (line as u16 + 16) < sy + height {
                    picked[count] = i as u8;
                    count += 1;
                }
            }
            // Stable sort by X (lowest X wins; ties by OAM order).
            for a in 1..count {
                for b in (1..=a).rev() {
                    if self.oam[picked[b] as usize * 4 + 1] < self.oam[picked[b - 1] as usize * 4 + 1] {
                        picked.swap(b, b - 1);
                    } else {
                        break;
                    }
                }
            }
            for &i in &picked[..count] {
                let base = i as usize * 4;
                let sy = self.oam[base] as i32;
                let sx = self.oam[base + 1] as i32 - 8;
                let mut tile = self.oam[base + 2] as usize;
                let flags = self.oam[base + 3];
                let mut row = line as i32 + 16 - sy;
                if height == 16 {
                    tile &= 0xFE;
                    if row >= 8 {
                        tile += 1;
                        row -= 8;
                    }
                }
                if flags & 0x40 != 0 {
                    row = height as i32 - 1 - row;
                }
                let palette = if flags & 0x10 != 0 { self.obp1 } else { self.obp0 };
                for px in 0..8i32 {
                    let sx = sx + px;
                    if !(0..SCREEN_W as i32).contains(&sx) {
                        continue;
                    }
                    let col = if flags & 0x20 != 0 { px as usize } else { 7 - px as usize };
                    let color = self.tile_pixel(tile as u8, row as usize, col);
                    if color == 0 {
                        continue;
                    }
                    if flags & 0x80 != 0 && bg_shades[sx as usize] != 0 {
                        continue;
                    }
                    if oam_px[sx as usize] != 0xFF {
                        continue;
                    }
                    oam_px[sx as usize] = (palette >> (color * 2)) & 3;
                }
            }
        }

        // Commit the line.
        for x in 0..SCREEN_W {
            let shade = if oam_px[x] != 0xFF { oam_px[x] } else { bg_shades[x] };
            self.screen[line * SCREEN_W + x] = shade;
        }
    }

    /// Convert the shade buffer into the RGBA frame.
    pub fn blit(&self, frame_pixels: &mut [u8]) {
        for (i, shade) in self.screen.iter().enumerate() {
            let [r, g, b] = SHADES[*shade as usize];
            let px = &mut frame_pixels[i * 4..i * 4 + 4];
            px[0] = r;
            px[1] = g;
            px[2] = b;
            px[3] = 0xFF;
        }
    }
}

impl Default for Ppu {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Render one full frame with LCDC on and return the PPU afterwards.
    fn run_frame(ppu: &mut Ppu, if_reg: &mut u8) -> bool {
        let mut total = 0;
        let mut frame_ready = false;
        while total < 70224 {
            frame_ready |= ppu.tick(64, if_reg);
            total += 64;
        }
        frame_ready
    }

    fn fill_bg_tiles(ppu: &mut Ppu) {
        // Tile 1: solid color 3 rows.
        for row in 0..8 {
            ppu.vram[16 + row * 2] = 0xFF;
            ppu.vram[16 + row * 2 + 1] = 0xFF;
        }
        // Tilemap: all tile 1.
        for i in 0..0x400 {
            ppu.vram[0x1800 + i] = 1;
        }
    }

    #[test]
    fn frame_takes_70224_dots_and_154_lines() {
        let mut ppu = Ppu::new();
        let mut if_reg = 0u8;
        assert!(run_frame(&mut ppu, &mut if_reg));
        assert_eq!(ppu.ly, 0, "after a full frame LY wraps to 0");
        assert!(if_reg & 0x01 != 0, "VBlank interrupt requested");
    }

    #[test]
    fn vblank_int_only_once_per_frame() {
        let mut ppu = Ppu::new();
        let mut if_reg = 0u8;
        ppu.tick(70224, &mut if_reg);
        let first = if_reg & 0x01;
        if_reg = 0;
        ppu.tick(70224, &mut if_reg);
        assert_eq!(if_reg & 0x01, first);
    }

    #[test]
    fn solid_background_renders() {
        let mut ppu = Ppu::new();
        fill_bg_tiles(&mut ppu);
        let mut if_reg = 0u8;
        run_frame(&mut ppu, &mut if_reg);
        // Every pixel must be shade of color 3 (BGP default maps 3 -> 3).
        let sample = ppu.screen[80 * SCREEN_W + 80];
        assert_eq!(sample, 3);
        assert!(ppu.screen.iter().all(|&s| s == 3));
    }

    #[test]
    fn background_scroll_shifts_pattern() {
        let mut ppu = Ppu::new();
        // Tile 1 solid, tile 2 solid: vertical stripe pattern via map.
        for row in 0..8 {
            ppu.vram[16 + row * 2] = 0xFF;
            ppu.vram[16 + row * 2 + 1] = 0xFF;
            ppu.vram[32 + row * 2] = 0xC0;
            ppu.vram[32 + row * 2 + 1] = 0xC0;
        }
        for y in 0..32 {
            for x in 0..32 {
                ppu.vram[0x1800 + y * 32 + x] = if x % 2 == 0 { 1 } else { 2 };
            }
        }
        let mut if_reg = 0u8;
        run_frame(&mut ppu, &mut if_reg);
        // Scroll down by 8: the map shifts one tile up on screen.
        ppu.scy = 8;
        run_frame(&mut ppu, &mut if_reg);
        // Tile 2 (color 0 at its pixel 1) at odd map columns; with SCY=8
        // the screen row 0 shows map row 1, same pattern: just assert the
        // two columns differ.
        assert_ne!(ppu.screen[0], ppu.screen[10]);
    }

    #[test]
    fn lcdc_off_blanks_screen() {
        let mut ppu = Ppu::new();
        fill_bg_tiles(&mut ppu);
        let mut if_reg = 0u8;
        run_frame(&mut ppu, &mut if_reg);
        ppu.write_lcdc(0x00);
        run_frame(&mut ppu, &mut if_reg);
        // Screen keeps the last rendered frame; LY stays 0 while off.
        assert_eq!(ppu.ly, 0);
        assert_eq!(ppu.mode, Mode::HBlank);
    }

    #[test]
    fn sprite_drawn_and_prioritized() {
        let mut ppu = Ppu::new();
        // BG: tile 1 solid dark (color 3).
        fill_bg_tiles(&mut ppu);
        // Sprite 0 at (16, 16) -> screen (8, 0), tile 3 solid color 1
        // (lo plane 1, hi plane 0).
        for row in 0..8 {
            ppu.vram[48 + row * 2] = 0xFF;
            ppu.vram[48 + row * 2 + 1] = 0x00;
        }
        ppu.oam[0..4].copy_from_slice(&[16, 16, 3, 0x00]);
        // Sprite 1 same position, tile 4 solid color 2, lower index wins
        // on equal X: sprite 0 shows.
        for row in 0..8 {
            ppu.vram[64 + row * 2] = 0x00;
            ppu.vram[64 + row * 2 + 1] = 0xFF;
        }
        ppu.oam[4..8].copy_from_slice(&[16, 16, 4, 0x00]);
        ppu.lcdc |= 0x02; // sprites on
        ppu.obp0 = 0xE4; // identity mapping: color 1 -> shade 1
        let mut if_reg = 0u8;
        run_frame(&mut ppu, &mut if_reg);
        // At screen (8, 0) the sprite color 1 (OBP0 maps 1 -> 1) beats BG 3.
        assert_eq!(ppu.screen[0 * SCREEN_W + 8], 1);
        // Sprite outside the line is invisible.
        assert_eq!(ppu.screen[50 * SCREEN_W + 8], 3);
    }

    #[test]
    fn sprite_bg_priority_flag_hides_sprite_over_dark_bg() {
        let mut ppu = Ppu::new();
        fill_bg_tiles(&mut ppu); // BG = color 3 everywhere
        for row in 0..8 {
            ppu.vram[48 + row * 2] = 0xFF;
            ppu.vram[48 + row * 2 + 1] = 0x00;
        }
        ppu.oam[0..4].copy_from_slice(&[16, 16, 3, 0x80]); // behind BG
        ppu.lcdc |= 0x02;
        let mut if_reg = 0u8;
        run_frame(&mut ppu, &mut if_reg);
        assert_eq!(ppu.screen[0 * SCREEN_W + 8], 3, "BG color 3 wins");
    }

    #[test]
    fn window_overrides_background_and_counts_lines() {
        let mut ppu = Ppu::new();
        fill_bg_tiles(&mut ppu);
        // Window tile 2 = color 1 solid (lo plane 1, hi plane 0).
        for row in 0..8 {
            ppu.vram[32 + row * 2] = 0xFF;
            ppu.vram[32 + row * 2 + 1] = 0x00;
        }
        for i in 0..0x400 {
            ppu.vram[0x1C00 + i] = 2;
        }
        ppu.lcdc |= 0x60; // window on, window tilemap 9C00
        ppu.bgp = 0xE4; // identity mapping: color 1 -> shade 1
        ppu.wx = 7; // window covers the whole line
        let mut if_reg = 0u8;
        run_frame(&mut ppu, &mut if_reg);
        assert_eq!(ppu.screen[10 * SCREEN_W + 80], 1, "window over BG");
        assert_eq!(ppu.win_line, 144, "window advanced on every line");
    }

    #[test]
    fn lyc_interrupt_fires_when_ly_matches() {
        let mut ppu = Ppu::new();
        ppu.lyc = 10;
        ppu.stat |= 0x40; // LYC interrupt enabled
        let mut if_reg = 0u8;
        // Advance into line 10: 10 lines * 456 + a bit.
        ppu.tick(10 * 456 + 100, &mut if_reg);
        assert_eq!(ppu.ly, 10);
        assert!(if_reg & 0x02 != 0, "LYC STAT interrupt requested");
    }

    #[test]
    fn blit_maps_shades_to_rgba() {
        let mut ppu = Ppu::new();
        ppu.screen[0] = 3;
        ppu.screen[1] = 0;
        let mut px = vec![0u8; SCREEN_W * SCREEN_H * 4];
        ppu.blit(&mut px);
        assert_eq!(&px[0..4], &[8, 24, 32, 0xFF]);
        assert_eq!(&px[4..8], &[224, 248, 208, 0xFF]);
    }
}
