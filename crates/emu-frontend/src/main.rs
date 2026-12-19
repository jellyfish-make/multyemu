//! multyemu desktop front-end.
//!
//! Opens a window, picks the console module from the ROM file extension,
//! loads the ROM and emulates one frame per redraw.

use std::env;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use emu_core::{Emulator, InputState};
use emu_gba::Gba;
use emu_md::MegaDrive;
use emu_dc::Dreamcast;
use emu_gb::GameBoy;
use emu_sms::{GameGear, Sms};
use emu_2600::Atari2600;
use emu_chip8::Chip8;
use emu_pce::Pce;
use emu_7800::Atari7800;
use emu_ngp::Ngp;
use emu_nes::Nes;
use emu_snes::Snes;
use pixels::{Pixels, SurfaceTexture};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

mod hud;

const SCALE: f64 = 3.0;

fn build_emulator(path: &str) -> Result<Box<dyn Emulator>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read '{path}': {e}"))?;
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "nes" => load_box(Nes::new(), &bytes),
        "gba" => load_box(Gba::new(), &bytes),
        "sfc" | "smc" => load_box(Snes::new(), &bytes),
        "md" | "gen" | "smd" => load_box(MegaDrive::new(), &bytes),
        "dc" | "gdi" | "cdi" => load_box(Dreamcast::new(), &bytes),
        "gb" | "gbc" => load_box(GameBoy::new(), &bytes),
        "sms" => load_box(Sms::new(), &bytes),
        "gg" => load_box(GameGear::new(), &bytes),
        "a26" => load_box(Atari2600::new(), &bytes),
        "ch8" => load_box(Chip8::new(), &bytes),
        "pce" => load_box(Pce::new(), &bytes),
        "a78" => load_box(Atari7800::new(), &bytes),
        "ngp" | "ngc" => load_box(Ngp::new(), &bytes),
        other => Err(format!(
            "unknown ROM type '.{other}' (supported: .nes, .gba, .sfc/.smc, .md/.gen/.smd, .dc/.gdi, .gb/.gbc, .sms, .gg, .a26, .ch8, .pce, .a78, .ngp/.ngc)"
        )),
    }
}

fn load_box<E: Emulator + 'static>(
    mut emu: E,
    bytes: &[u8],
) -> Result<Box<dyn Emulator>, String> {
    emu.load_rom(bytes)?;
    Ok(Box::new(emu))
}

/// Target frame time: 60 Hz for every module, PAL timing comes later.
const FRAME_TIME: Duration = Duration::from_micros(16_667);

struct App {
    emu: Box<dyn Emulator>,
    rom_name: String,
    window: Option<Arc<Window>>,
    pixels: Option<Pixels<'static>>,
    pads: [InputState; 2],
    last_frame: Instant,
    halt_shown: bool,
    show_hud: bool,
    /// Ctrl+O: answer channel of the file dialog running on another thread.
    pending_open: Option<Receiver<Option<PathBuf>>>,
    /// Keyboard modifiers as of the last ModifiersChanged event.
    modifiers: winit::event::Modifiers,
}

impl App {
    /// Player 0: standard console layout. Player 1: extra keys used by
    /// CHIP-8 (rows 3-4 of its keypad).
    fn rebuild_pads(&mut self, key: PhysicalKey, down: bool) {
        // On CHIP-8 the arrows reach the classic 2/4/6/8 cross used by
        // BRIX, Matopeli and friends; on every other console they are the
        // player-1 d-pad. The 4x4 grid (1234/QWER/ASDF/ZXCV) still covers
        // all 16 CHIP-8 keys.
        let chip8 = self.emu.name() == "CHIP-8";
        match key {
            PhysicalKey::Code(KeyCode::KeyZ) => {
                if chip8 {
                    self.pads[1].up = down; // CHIP-8 key A, solo quello
                } else {
                    self.pads[0].a = down;
                }
            }
            PhysicalKey::Code(KeyCode::KeyX) => {
                if chip8 {
                    self.pads[1].down = down; // CHIP-8 key 0, solo quello
                } else {
                    self.pads[0].b = down;
                }
            }
            PhysicalKey::Code(KeyCode::ShiftLeft) | PhysicalKey::Code(KeyCode::ShiftRight) => {
                self.pads[0].select = down
            }
            PhysicalKey::Code(KeyCode::Enter) => self.pads[0].start = down,
            PhysicalKey::Code(KeyCode::ArrowUp) => {
                if chip8 {
                    self.pads[0].b = down; // CHIP-8 key 2
                } else {
                    self.pads[0].up = down;
                }
            }
            PhysicalKey::Code(KeyCode::ArrowDown) => {
                if chip8 {
                    self.pads[1].b = down; // CHIP-8 key 8
                } else {
                    self.pads[0].down = down;
                }
            }
            PhysicalKey::Code(KeyCode::ArrowLeft) => {
                if chip8 {
                    self.pads[0].up = down; // CHIP-8 key 4
                } else {
                    self.pads[0].left = down;
                }
            }
            PhysicalKey::Code(KeyCode::ArrowRight) => {
                if chip8 {
                    self.pads[0].left = down; // CHIP-8 key 6
                } else {
                    self.pads[0].right = down;
                }
            }

            PhysicalKey::Code(KeyCode::Digit1) => self.pads[0].a = down,
            PhysicalKey::Code(KeyCode::Digit2) => self.pads[0].b = down,
            PhysicalKey::Code(KeyCode::Digit3) => self.pads[0].select = down,
            PhysicalKey::Code(KeyCode::Digit4) => self.pads[0].start = down,
            PhysicalKey::Code(KeyCode::KeyQ) => self.pads[0].up = down,
            PhysicalKey::Code(KeyCode::KeyW) => self.pads[0].down = down,
            PhysicalKey::Code(KeyCode::KeyE) => self.pads[0].left = down,
            PhysicalKey::Code(KeyCode::KeyR) => self.pads[0].right = down,

            PhysicalKey::Code(KeyCode::KeyA) => self.pads[1].a = down,    // key 7
            PhysicalKey::Code(KeyCode::KeyS) => self.pads[1].b = down,    // key 8
            PhysicalKey::Code(KeyCode::KeyD) => self.pads[1].select = down, // key 9
            PhysicalKey::Code(KeyCode::KeyF) => self.pads[1].start = down, // key E
            PhysicalKey::Code(KeyCode::KeyC) => self.pads[1].left = down, // key B
            PhysicalKey::Code(KeyCode::KeyV) => self.pads[1].right = down, // key F
            _ => {}
        }
    }

    /// Replace the running emulator with the ROM at `path`.
    fn open_rom(&mut self, path: &Path) {
        match build_emulator(&path.to_string_lossy()) {
            Ok(emu) => {
                self.rom_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("?")
                    .to_string();
                self.emu = emu;
                self.pads = [InputState::default(); 2];
                self.emu.set_input(0, &self.pads[0]);
                self.emu.set_input(1, &self.pads[1]);
                self.halt_shown = false;
                self.last_frame = Instant::now();
                self.rebuild_surface();
            }
            Err(e) => {
                log::error!("cannot open '{}': {e}", path.display());
                if let Some(window) = &self.window {
                    window.set_title(&format!("multyemu - ROM non aperta ({e})"));
                }
            }
        }
    }

    /// Recreate the pixel surface after the emulator (and its frame size) changed.
    fn rebuild_surface(&mut self) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let (w, h) = (self.emu.frame().width, self.emu.frame().height);
        window.set_title(&format!("multyemu - {} - {}", self.emu.name(), self.rom_name));
        window.request_inner_size(LogicalSize::new(w as f64 * SCALE, h as f64 * SCALE));
        let size = window.inner_size();
        let pixels = Pixels::new(w, h, SurfaceTexture::new(size.width, size.height, window))
            .expect("create pixel surface");
        self.pixels = Some(pixels);
    }

    /// Ask the OS for a ROM file; the answer arrives through `pending_open`
    /// because a modal dialog must not block the event loop.
    #[cfg(windows)]
    fn pick_rom_dialog(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let file = rfd::FileDialog::new()
                .set_title("Apri una ROM")
                .add_filter(
                    "ROM supportate",
                    &[
                        "nes", "ch8", "gb", "gbc", "gba", "sms", "gg", "a26", "sfc", "smc", "md",
                        "gen", "smd", "pce", "a78", "ngp", "ngc", "gdi", "cdi",
                    ],
                )
                .pick_file();
            let _ = tx.send(file);
        });
        self.pending_open = Some(rx);
    }

    #[cfg(not(windows))]
    fn pick_rom_dialog(&mut self) {
        log::info!("file dialog unavailable on this platform: drop a ROM on the window");
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let (w, h) = (self.emu.frame().width, self.emu.frame().height);
        let attrs = Window::default_attributes()
            .with_title(format!("multyemu - {} - {}", self.emu.name(), self.rom_name))
            .with_inner_size(LogicalSize::new(w as f64 * SCALE, h as f64 * SCALE))
            .with_resizable(true);
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let size = window.inner_size();
        let pixels = Pixels::new(
            w,
            h,
            SurfaceTexture::new(size.width, size.height, window.clone()),
        )
        .expect("create pixel surface");
        self.window = Some(window);
        self.pixels = Some(pixels);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::DroppedFile(path) => self.open_rom(&path),
            WindowEvent::ModifiersChanged(m) => self.modifiers = m,
            WindowEvent::KeyboardInput { event, .. } => {
                let down = event.state.is_pressed();
                if down {
                    match &event.logical_key {
                        winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape) => {
                            event_loop.exit()
                        }
                        winit::keyboard::Key::Character(c)
                            if c.eq_ignore_ascii_case("o") && self.modifiers.state().control_key() =>
                        {
                            self.pick_rom_dialog()
                        }
                        winit::keyboard::Key::Named(winit::keyboard::NamedKey::F5) => {
                            self.emu.reset()
                        }
                        winit::keyboard::Key::Named(winit::keyboard::NamedKey::F1) => {
                            self.show_hud = !self.show_hud
                        }
                        _ => {}
                    }
                }
                self.rebuild_pads(event.physical_key, down);
                self.emu.set_input(0, &self.pads[0]);
                self.emu.set_input(1, &self.pads[1]);
            }
            WindowEvent::Resized(size) => {
                if let Some(pixels) = &mut self.pixels {
                    let _ = pixels.resize_surface(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                // Frame pacing: run the emulation only at the target rate,
                // render whatever the last frame produced.
                let now = Instant::now();
                let ran = now.duration_since(self.last_frame) >= FRAME_TIME;
                if ran {
                    self.last_frame = now;
                    self.emu.run_frame();
                    if self.emu.halted() && !self.halt_shown {
                        self.halt_shown = true;
                        if let Some(window) = &self.window {
                            window.set_title(&format!(
                                "multyemu - {} - {} [CPU ferma: istruzione non implementata]",
                                self.emu.name(),
                                self.rom_name
                            ));
                        }
                    }
                }
                if let Some(pixels) = &mut self.pixels {
                    pixels
                        .frame_mut()
                        .copy_from_slice(&self.emu.frame().pixels);
                    let f = self.emu.frame();
                    if self.show_hud {
                        hud::draw(
                            pixels.frame_mut(),
                            f.width,
                            f.height,
                            &self.pads,
                            self.emu.name() == "CHIP-8",
                            self.emu.halted(),
                        );
                    }
                    if let Err(e) = pixels.render() {
                        log::error!("render failed: {e}");
                        event_loop.exit();
                        return;
                    }
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(
                    Instant::now() + FRAME_TIME,
                ));
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(rx) = &self.pending_open {
            match rx.try_recv() {
                Ok(Some(path)) => {
                    self.pending_open = None;
                    self.open_rom(&path);
                }
                Ok(None) => self.pending_open = None,
                Err(_) => {}
            }
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

fn main() {
    env_logger::init();

    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: multyemu <rom> (supported: .nes .gba .sfc/.smc .md/.gen/.smd .dc/.gdi .gb/.gbc .sms .gg .a26 .ch8 .pce .a78 .ngp/.ngc)");
        std::process::exit(2);
    }

    let emu = match build_emulator(&args[1]) {
        Ok(emu) => emu,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    };

    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    let rom_name = Path::new(&args[1])
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&args[1])
        .to_string();
    let mut app = App {
        emu,
        rom_name,
        window: None,
        pixels: None,
        pads: [InputState::default(); 2],
        last_frame: Instant::now(),
        halt_shown: false,
        show_hud: true,
        pending_open: None,
        modifiers: winit::event::Modifiers::default(),
    };
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use emu_core::Emulator;
    use winit::keyboard::{KeyCode, PhysicalKey};

    fn app(chip8: bool) -> App {
        let emu: Box<dyn Emulator> = if chip8 {
            Box::new(Chip8::new())
        } else {
            Box::new(Nes::new())
        };
        App {
            emu,
            rom_name: "test".into(),
            window: None,
            pixels: None,
            pads: [InputState::default(); 2],
            last_frame: Instant::now(),
            halt_shown: false,
            show_hud: true,
            pending_open: None,
            modifiers: winit::event::Modifiers::default(),
        }
    }

    fn press(app: &mut App, code: KeyCode) {
        app.rebuild_pads(PhysicalKey::Code(code), true);
        app.emu.set_input(0, &app.pads[0]);
        app.emu.set_input(1, &app.pads[1]);
    }

    #[test]
    fn zx_light_exactly_one_chip8_key() {
        let mut a = app(true);
        press(&mut a, KeyCode::KeyZ);
        let keys = hud::chip8_keypad(&a.pads);
        assert!(keys[0xA]);
        assert!(!keys[0x1]);
        assert_eq!(keys.iter().filter(|&&k| k).count(), 1);

        let mut a = app(true);
        press(&mut a, KeyCode::KeyX);
        let keys = hud::chip8_keypad(&a.pads);
        assert!(keys[0x0]);
        assert!(!keys[0x2]);
        assert_eq!(keys.iter().filter(|&&k| k).count(), 1);
    }

    #[test]
    fn zx_are_console_ab_elsewhere() {
        let mut a = app(false);
        press(&mut a, KeyCode::KeyZ);
        assert!(a.pads[0].a);
        assert!(!a.pads[1].up);

        let mut a = app(false);
        press(&mut a, KeyCode::KeyX);
        assert!(a.pads[0].b);
        assert!(!a.pads[1].down);
    }

    #[test]
    fn open_rom_swaps_emulator_and_ignores_invalid_files() {
        let mut a = app(false);
        assert_eq!(a.emu.name(), "NES");
        let dir = std::env::temp_dir();
        let rom = dir.join("multyemu-open-test.ch8");
        std::fs::write(&rom, [0x12, 0x00]).unwrap();
        a.open_rom(&rom);
        assert_eq!(a.emu.name(), "CHIP-8");
        assert_eq!(a.rom_name, "multyemu-open-test.ch8");
        let _ = std::fs::remove_file(&rom);

        let bad = dir.join("multyemu-open-test.xyz");
        std::fs::write(&bad, [0]).unwrap();
        a.open_rom(&bad);
        assert_eq!(a.emu.name(), "CHIP-8", "a failed open must keep the running emulator");
        let _ = std::fs::remove_file(&bad);
    }

    #[test]
    fn arrows_reach_chip8_cross() {
        let mut a = app(true);
        press(&mut a, KeyCode::ArrowRight);
        let keys = hud::chip8_keypad(&a.pads);
        assert!(keys[0x6]);
        assert_eq!(keys.iter().filter(|&&k| k).count(), 1);
    }
}
