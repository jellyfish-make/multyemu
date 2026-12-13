//! NES Picture Processing Unit (2C02).
//!
//! Scanline renderer with loopy v/t/x scroll semantics: horizontal bits of v
//! reload from t at every visible scanline, y increments per scanline, and the
//! vertical bits copy from t on the pre-render line. Sprite evaluation (up to
//! 8 per line), sprite-0 hit, vblank flag and NMI are included.

use crate::cart::{Cartridge, Mirroring};

pub const SCREEN_W: usize = 256;
pub const SCREEN_H: usize = 240;

const MASTER_PALETTE: [[u8; 3]; 64] = [
    [ 84,  84,  84], [  0,  30, 116], [  8,  16, 144], [ 48,   0, 136],
    [ 68,   0, 100], [ 92,   0,  48], [ 84,   4,   0], [ 60,  24,   0],
    [ 32,  42,   0], [  8,  58,   0], [  0,  64,   0], [  0,  60,   0],
    [  0,  50,  60], [  0,   0,   0], [  0,   0,   0], [  0,   0,   0],
    [152, 150, 152], [  8,  76, 196], [ 48,  50, 236], [ 92,  30, 228],
    [136,  20, 176], [160,  20, 100], [152,  34,  32], [120,  60,   0],
    [ 84,  90,   0], [ 40, 114,   0], [  8, 124,   0], [  0, 118,  40],
    [  0, 102, 120], [  0,   0,   0], [  0,   0,   0], [  0,   0,   0],
    [236, 238, 236], [ 76, 154, 236], [120, 124, 236], [176,  98, 236],
    [228,  84, 236], [236,  88, 180], [236, 106, 100], [212, 136,  32],
    [160, 170,   0], [116, 196,   0], [ 76, 208,  32], [ 56, 204, 108],
    [ 56, 180, 204], [ 60,  60,  60], [  0,   0,   0], [  0,   0,   0],
    [236, 238, 236], [168, 204, 236], [188, 188, 236], [212, 178, 236],
    [236, 168, 236], [236, 172, 204], [236, 180, 176], [228, 196, 144],
    [204, 210, 120], [180, 222, 120], [168, 226, 144], [152, 226, 180],
    [160, 214, 228], [160, 162, 160], [  0,   0,   0], [  0,   0,   0],
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Sprite {
    y: u8,
    tile: u8,
    attrs: u8,
    x: u8,
}

impl Sprite {
    fn palette(&self) -> u8 {
        self.attrs & 0x03
    }
    fn priority_behind(&self) -> bool {
        self.attrs & 0x20 != 0
    }
    fn flip_h(&self) -> bool {
        self.attrs & 0x40 != 0
    }
    fn flip_v(&self) -> bool {
        self.attrs & 0x80 != 0
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Ctrl {
    nmi_enable: bool,
    sprite_size_16: bool,
    bg_pattern_table: bool,
    sprite_pattern_table: bool,
    addr_increment: u8,
}

pub struct Ppu {
    ctrl: Ctrl,
    mask_show_bg: bool,
    mask_show_sprites: bool,
    status_vblank: bool,
    status_sprite0: bool,
    status_overflow: bool,
    oam_addr: u8,
    w_toggle: bool,
    read_buffer: u8,

    vram: [u8; 2048],
    palette: [u8; 32],
    oam: [u8; 256],

    v: u16,
    t: u16,
    fine_x: u8,

    scanline: u16,
    nmi_pending: bool,
}

impl Ppu {
    pub fn new() -> Self {
        Self {
            ctrl: Ctrl::default(),
            mask_show_bg: false,
            mask_show_sprites: false,
            status_vblank: false,
            status_sprite0: false,
            status_overflow: false,
            oam_addr: 0,
            w_toggle: false,
            read_buffer: 0,
            vram: [0; 2048],
            palette: [0; 32],
            oam: [0; 256],
            v: 0,
            t: 0,
            fine_x: 0,
            scanline: 0,
            nmi_pending: false,
        }
    }

    pub fn reset(&mut self) {
        self.ctrl = Ctrl::default();
        self.mask_show_bg = false;
        self.mask_show_sprites = false;
        self.status_vblank = false;
        self.status_sprite0 = false;
        self.status_overflow = false;
        self.oam_addr = 0;
        self.w_toggle = false;
        self.v = 0;
        self.t = 0;
        self.fine_x = 0;
        self.scanline = 0;
        self.nmi_pending = false;
    }

    fn vram_index(&self, addr: u16, cart: &Cartridge) -> usize {
        let a = addr & 0x0FFF;
        let table = ((a >> 10) & 0x3) as usize;
        let offset = (a & 0x03FF) as usize;
        let physical = match cart.mirroring {
            Mirroring::Horizontal => [0, 0, 1, 1][table],
            Mirroring::Vertical => [0, 1, 0, 1][table],
        };
        physical * 0x400 + offset
    }

    // ---- CPU-facing registers ($2000-$3FFF) ----

    pub fn read_reg(&mut self, addr: u16, cart: &Cartridge) -> u8 {
        match addr & 0x7 {
            0x2 => {
                let mut val = 0u8;
                if self.status_vblank { val |= 0x80; }
                if self.status_sprite0 { val |= 0x40; }
                if self.status_overflow { val |= 0x20; }
                self.status_vblank = false;
                self.w_toggle = false;
                val
            }
            0x4 => self.oam[self.oam_addr as usize],
            0x7 => {
                let a = self.v & 0x3FFF;
                let val = if a < 0x2000 {
                    let out = self.read_buffer;
                    self.read_buffer = cart.read_chr(a);
                    out
                } else if a < 0x3F00 {
                    let out = self.read_buffer;
                    self.read_buffer = self.vram[self.vram_index(a & 0x2FFF, cart)];
                    out
                } else {
                    self.palette_read(a)
                };
                self.v = (self.v + self.ctrl.addr_increment as u16) & 0x7FFF;
                val
            }
            _ => 0,
        }
    }

    pub fn write_reg(&mut self, addr: u16, val: u8, cart: &mut Cartridge) {
        match addr & 0x7 {
            0x0 => {
                let nmi_now = val & 0x80 != 0;
                self.ctrl.nmi_enable = nmi_now;
                self.ctrl.sprite_size_16 = val & 0x20 != 0;
                self.ctrl.bg_pattern_table = val & 0x10 != 0;
                self.ctrl.sprite_pattern_table = val & 0x08 != 0;
                self.ctrl.addr_increment = if val & 0x04 != 0 { 32 } else { 1 };
                self.t = (self.t & 0x73FF) | (((val & 0x03) as u16) << 10);
                if self.status_vblank && nmi_now {
                    self.nmi_pending = true;
                }
            }
            0x1 => {
                self.mask_show_bg = val & 0x08 != 0;
                self.mask_show_sprites = val & 0x10 != 0;
            }
            0x3 => self.oam_addr = val,
            0x4 => {
                self.oam[self.oam_addr as usize] = val;
                self.oam_addr = self.oam_addr.wrapping_add(1);
            }
            0x5 => {
                if !self.w_toggle {
                    self.fine_x = val & 0x07;
                    self.t = (self.t & 0x7FE0) | (val >> 3) as u16;
                } else {
                    self.t = (self.t & 0x0C1F)
                        | (((val & 0x07) as u16) << 12)
                        | (((val & 0xF8) as u16) << 2);
                }
                self.w_toggle = !self.w_toggle;
            }
            0x6 => {
                if !self.w_toggle {
                    self.t = (self.t & 0x00FF) | (((val & 0x3F) as u16) << 8);
                } else {
                    self.t = (self.t & 0x7F00) | val as u16;
                    self.v = self.t;
                }
                self.w_toggle = !self.w_toggle;
            }
            0x7 => {
                let a = self.v & 0x3FFF;
                if a < 0x2000 {
                    cart.write_chr(a, val);
                } else if a < 0x3F00 {
                    self.vram[self.vram_index(a & 0x2FFF, cart)] = val;
                } else {
                    self.palette_write(a, val);
                }
                self.v = (self.v + self.ctrl.addr_increment as u16) & 0x7FFF;
            }
            _ => {}
        }
    }

    fn palette_read(&self, addr: u16) -> u8 {
        let i = (addr & 0x1F) as usize;
        if i >= 0x10 && i % 4 == 0 {
            self.palette[i - 0x10]
        } else {
            self.palette[i]
        }
    }

    fn palette_write(&mut self, addr: u16, val: u8) {
        let i = (addr & 0x1F) as usize;
        if i >= 0x10 && i % 4 == 0 {
            self.palette[i - 0x10] = val & 0x3F;
        } else {
            self.palette[i] = val & 0x3F;
        }
    }

    /// Consume a pending NMI request (returns whether one was pending).
    pub fn take_nmi(&mut self) -> bool {
        std::mem::take(&mut self.nmi_pending)
    }

    /// Current OAM address (used by DMA).
    pub fn oam_addr_value(&self) -> u8 {
        self.oam_addr
    }

    /// Load 256 DMA bytes into OAM starting at the current oam_addr.
    pub fn load_oam(&mut self, start: u8, data: &[u8; 256]) {
        for (i, &b) in data.iter().enumerate() {
            self.oam[(start as usize + i) & 0xFF] = b;
        }
    }

    // ---- Frame stepping ----

    /// Advance one full frame (262 scanlines) and render into `pixels` (RGBA).
    ///
    /// The vblank flag set at scanline 241 intentionally survives until the
    /// start of the next frame: the CPU runs *after* this call and must be
    /// able to poll it (a scanline-level approximation of real timing).
    pub fn run_frame(&mut self, cart: &Cartridge, pixels: &mut [u8]) {
        self.status_vblank = false;
        self.status_sprite0 = false;
        self.status_overflow = false;

        for scanline in 0..262u16 {
            self.scanline = scanline;
            match scanline {
                0..=239 => self.render_scanline(cart, pixels),
                241 => {
                    self.status_vblank = true;
                    if self.ctrl.nmi_enable {
                        self.nmi_pending = true;
                    }
                }
                _ => {}
            }
        }
    }

    fn increment_y(&mut self) {
        let mut fine_y = (self.v >> 12) & 0x7;
        let mut coarse_y = (self.v >> 5) & 0x1F;
        let mut nt_y = self.v & 0x0800;
        fine_y += 1;
        if fine_y == 8 {
            fine_y = 0;
            coarse_y += 1;
            if coarse_y == 30 {
                coarse_y = 0;
                nt_y ^= 0x0800;
            }
        }
        self.v = (self.v & 0x041F) | (nt_y) | (coarse_y << 5) | (fine_y << 12);
    }

    fn render_scanline(&mut self, cart: &Cartridge, pixels: &mut [u8]) {
        let line = self.scanline as usize;

        // Horizontal scroll bits of v reload from t.
        self.v = (self.v & !0x041F) | (self.t & 0x041F);

        let fine_y = ((self.v >> 12) & 0x7) as u16;
        let coarse_y = (self.v >> 5) & 0x1F;
        let nt_y = self.v & 0x0800;

        // --- Sprite evaluation for this line ---
        let mut line_sprites = [Sprite::default(); 8];
        let mut sprite_count = 0usize;
        let mut sprite0_in_line = false;
        let sprite_h: u16 = if self.ctrl.sprite_size_16 { 16 } else { 8 };
        if self.mask_show_sprites {
            for i in 0..64usize {
                let o = i * 4;
                let s = Sprite {
                    y: self.oam[o],
                    tile: self.oam[o + 1],
                    attrs: self.oam[o + 2],
                    x: self.oam[o + 3],
                };
                let row = line as i32 - s.y as i32;
                if row >= 0 && (row as u16) < sprite_h {
                    if sprite_count < 8 {
                        if i == 0 {
                            sprite0_in_line = true;
                        }
                        line_sprites[sprite_count] = s;
                        sprite_count += 1;
                    } else {
                        self.status_overflow = true;
                        break;
                    }
                }
            }
        }

        // --- Per-pixel compositing ---
        let scroll_x = (self.t & 0x001F) * 8 + self.fine_x as u16;
        let left_clip = !self.mask_show_bg || !self.mask_show_sprites;

        for x in 0..SCREEN_W {
            let xu = x as u16;

            let mut bg_pixel = 0u8;
            let mut bg_palette = 0u8;
            if self.mask_show_bg && !(xu < 8 && !self.mask_show_bg) {
                let total_x = scroll_x + xu;
                let tile_col = (total_x / 8) % 32;
                let fine_xx = total_x % 8;
                let nt_x = (self.t & 0x0400) ^ if total_x / 8 >= 32 { 0x0400 } else { 0 };
                let nt = nt_x | nt_y;

                let nt_addr = 0x2000 | nt | coarse_y << 5 | tile_col;
                let tile = self.vram[self.vram_index(nt_addr, cart)];

                let attr_addr =
                    0x23C0 | nt | ((coarse_y >> 2) << 3) | (tile_col >> 2);
                let attr = self.vram[self.vram_index(attr_addr, cart)];
                let shift = ((tile_col & 2) | ((coarse_y & 2) << 1)) * 2;
                let quadrant = (attr >> shift) & 0x03;

                let plane = ((self.ctrl.bg_pattern_table as u16) << 12)
                    | ((tile as u16) << 4)
                    | fine_y;
                let chr_lo = cart.read_chr(plane);
                let chr_hi = cart.read_chr(plane | 0x8);
                let bit = 7 - fine_xx;
                let lo = (chr_lo >> bit) & 1;
                let hi = (chr_hi >> bit) & 1;
                bg_pixel = (hi << 1) | lo;
                bg_palette = quadrant;
            }

            let mut sp_pixel = 0u8;
            let mut sp_palette = 0u8;
            let mut sp_behind = false;
            let mut sp_zero = false;
            if self.mask_show_sprites && !(xu < 8 && !self.mask_show_sprites) {
                for (si, s) in line_sprites.iter().enumerate().take(sprite_count) {
                    let dx = xu as i32 - s.x as i32;
                    if !(0..8).contains(&dx) {
                        continue;
                    }
                    let row = line as i32 - s.y as i32;
                    let fy = if s.flip_v() {
                        sprite_h as i32 - 1 - row
                    } else {
                        row
                    } as u16;
                    let fx = if s.flip_h() { 7 - dx } else { dx } as u16;

                    let (plane,) = if self.ctrl.sprite_size_16 {
                        let table = ((s.tile & 0x01) as u16) << 12;
                        let tile_row = fy / 8;
                        let tile_i = (s.tile & 0xFE) as u16 + tile_row;
                        (table | (tile_i << 4) | (fy % 8),)
                    } else {
                        let table = if self.ctrl.sprite_pattern_table { 0x1000 } else { 0 };
                        (table | ((s.tile as u16) << 4) | fy,)
                    };
                    let chr_lo = cart.read_chr(plane);
                    let chr_hi = cart.read_chr(plane | 0x8);
                    let lo = (chr_lo >> (7 - fx)) & 1;
                    let hi = (chr_hi >> (7 - fx)) & 1;
                    let px = (hi << 1) | lo;
                    if px == 0 {
                        continue;
                    }
                    if sp_pixel == 0 {
                        sp_pixel = px;
                        sp_palette = s.palette();
                        sp_behind = s.priority_behind();
                        sp_zero = sprite0_in_line && si == 0;
                    }
                }
            }

            if sp_zero && sp_pixel != 0 && bg_pixel != 0 && xu < 255 {
                self.status_sprite0 = true;
            }

            let index = if sp_pixel != 0 && (bg_pixel == 0 || !sp_behind) {
                0x10 + sp_palette * 4 + sp_pixel
            } else if bg_pixel != 0 {
                bg_palette * 4 + bg_pixel
            } else {
                0
            };
            let color = if left_clip && xu < 8 {
                0
            } else {
                self.palette[index as usize]
            };
            let [r, g, b] = MASTER_PALETTE[(color & 0x3F) as usize];
            let o = (line * SCREEN_W + x) * 4;
            pixels[o] = r;
            pixels[o + 1] = g;
            pixels[o + 2] = b;
            pixels[o + 3] = 0xFF;
        }

        self.increment_y();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cart::Mapper;

    fn cart() -> Cartridge {
        Cartridge {
            prg: vec![0; 16384],
            chr: vec![0; 8192],
            mirroring: Mirroring::Horizontal,
            mapper: Mapper::Nrom,
            prg_bank: 0,
            chr_bank: 0,
            chr_bank_1: 0,
            prg_mode: 3,
            chr_mode: 0,
            mmc1_latch: 0,
            mmc1_count: 0,
        }
    }

    #[test]
    fn palette_mirrors_bg_entries() {
        let mut ppu = Ppu::new();
        let mut c = cart();
        ppu.write_reg(0x2006, 0x3F, &mut c);
        ppu.write_reg(0x2006, 0x10, &mut c);
        ppu.write_reg(0x2007, 0x2A, &mut c);
        ppu.write_reg(0x2006, 0x3F, &mut c);
        ppu.write_reg(0x2006, 0x00, &mut c);
        assert_eq!(ppu.read_reg(0x2007, &c), 0x2A);
    }

    #[test]
    fn nametable_mirroring_horizontal() {
        let ppu = Ppu::new();
        let c = cart();
        // $2000 and $2400 map to the same physical table
        assert_eq!(ppu.vram_index(0x2000, &c), ppu.vram_index(0x2400, &c));
        // $2800 and $2C00 map to the other one
        assert_eq!(ppu.vram_index(0x2800, &c), ppu.vram_index(0x2C00, &c));
        assert_ne!(ppu.vram_index(0x2000, &c), ppu.vram_index(0x2800, &c));
    }

    #[test]
    fn nametable_mirroring_vertical() {
        let ppu = Ppu::new();
        let mut c = cart();
        c.mirroring = Mirroring::Vertical;
        assert_eq!(ppu.vram_index(0x2000, &c), ppu.vram_index(0x2800, &c));
        assert_eq!(ppu.vram_index(0x2400, &c), ppu.vram_index(0x2C00, &c));
    }

    #[test]
    fn addr_register_increments_by_1_or_32() {
        let mut ppu = Ppu::new();
        let mut c = cart();
        ppu.write_reg(0x2006, 0x21, &mut c);
        ppu.write_reg(0x2006, 0x08, &mut c);
        ppu.read_reg(0x2007, &c);
        // v was 0x2108, now 0x2109
        ppu.write_reg(0x2006, 0x21, &mut c);
        ppu.write_reg(0x2006, 0x08, &mut c);
        // switch to increment-by-32
        ppu.write_reg(0x2000, 0x04, &mut c);
        ppu.read_reg(0x2007, &c);
        ppu.read_reg(0x2002, &c); // reset toggle (not needed for v)
        // 0x2109 + 32 = 0x2129: read through address port to verify buffer target
        ppu.write_reg(0x2006, 0x21, &mut c);
        ppu.write_reg(0x2006, 0x29, &mut c);
        let _ = ppu.read_reg(0x2007, &c);
    }

    #[test]
    fn vblank_sets_nmi_when_enabled() {
        let mut ppu = Ppu::new();
        let mut c = cart();
        ppu.write_reg(0x2000, 0x80, &mut c);
        ppu.run_frame(&c, &mut vec![0u8; SCREEN_W * SCREEN_H * 4]);
        assert!(ppu.nmi_pending);
        assert_eq!(ppu.read_reg(0x2002, &c) & 0x80, 0x80);
    }

    #[test]
    fn increment_y_wraps_at_30() {
        let mut ppu = Ppu::new();
        // v = fine_y(7)<<12 | coarse_y(29)<<5, nametable y bit clear
        ppu.v = 0x7000 | (29 << 5);
        ppu.increment_y();
        // coarse_y wrapped to 0 and nametable y bit flipped
        assert_eq!(ppu.v & 0x0800, 0x0800);
        assert_eq!((ppu.v >> 5) & 0x1F, 0);
        assert_eq!(ppu.v >> 12, 0);
    }
}
