//! multyemu desktop front-end.
//!
//! Opens a window, picks the console module from the ROM file extension,
//! loads the ROM and emulates one frame per redraw.

use std::env;
use std::sync::Arc;

use emu_core::{Emulator, InputState};
use emu_gba::Gba;
use emu_md::MegaDrive;
use emu_dc::Dreamcast;
use emu_nes::Nes;
use emu_snes::Snes;
use pixels::{Pixels, SurfaceTexture};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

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
        other => Err(format!(
            "unknown ROM type '.{other}' (supported: .nes, .gba, .sfc/.smc, .md/.gen/.smd, .dc/.gdi)"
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

struct App {
    emu: Box<dyn Emulator>,
    window: Option<Arc<Window>>,
    pixels: Option<Pixels<'static>>,
    pad: InputState,
}

impl App {
    fn rebuild_pad(&mut self, key: PhysicalKey, down: bool) {
        match key {
            PhysicalKey::Code(KeyCode::KeyZ) => self.pad.a = down,
            PhysicalKey::Code(KeyCode::KeyX) => self.pad.b = down,
            PhysicalKey::Code(KeyCode::ShiftLeft) | PhysicalKey::Code(KeyCode::ShiftRight) => {
                self.pad.select = down
            }
            PhysicalKey::Code(KeyCode::Enter) => self.pad.start = down,
            PhysicalKey::Code(KeyCode::ArrowUp) => self.pad.up = down,
            PhysicalKey::Code(KeyCode::ArrowDown) => self.pad.down = down,
            PhysicalKey::Code(KeyCode::ArrowLeft) => self.pad.left = down,
            PhysicalKey::Code(KeyCode::ArrowRight) => self.pad.right = down,
            _ => {}
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let (w, h) = (self.emu.frame().width, self.emu.frame().height);
        let attrs = Window::default_attributes()
            .with_title(format!("multyemu - {}", self.emu.name()))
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
            WindowEvent::KeyboardInput { event, .. } => {
                let down = event.state.is_pressed();
                if down {
                    match &event.logical_key {
                        winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape) => {
                            event_loop.exit()
                        }
                        winit::keyboard::Key::Named(winit::keyboard::NamedKey::F5) => {
                            self.emu.reset()
                        }
                        _ => {}
                    }
                }
                self.rebuild_pad(event.physical_key, down);
                self.emu.set_input(0, &self.pad);
            }
            WindowEvent::Resized(size) => {
                if let Some(pixels) = &mut self.pixels {
                    let _ = pixels.resize_surface(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                self.emu.run_frame();
                if let Some(pixels) = &mut self.pixels {
                    pixels
                        .frame_mut()
                        .copy_from_slice(&self.emu.frame().pixels);
                    if let Err(e) = pixels.render() {
                        log::error!("render failed: {e}");
                        event_loop.exit();
                        return;
                    }
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

fn main() {
    env_logger::init();

    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: multyemu <rom> (supported: .nes .gba .sfc/.smc .md/.gen/.smd)");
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
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        emu,
        window: None,
        pixels: None,
        pad: InputState::default(),
    };
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
