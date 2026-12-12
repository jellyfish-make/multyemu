//! multyemu desktop front-end.
//!
//! Opens a window, loads the ROM given on the command line and emulates one
//! frame per redraw.

use std::env;
use std::sync::Arc;

use emu_core::{Emulator, InputState};
use emu_nes::Nes;
use pixels::{Pixels, SurfaceTexture};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

const BASE_WIDTH: u32 = 256;
const BASE_HEIGHT: u32 = 240;
const SCALE: f64 = 3.0;

struct App {
    nes: Nes,
    window: Option<Arc<Window>>,
    pixels: Option<Pixels<'static>>,
    pad: InputState,
}

impl App {
    fn new(rom_path: &str) -> Self {
        let mut nes = Nes::new();
        match std::fs::read(rom_path) {
            Ok(bytes) => {
                if let Err(e) = nes.load_rom(&bytes) {
                    eprintln!("error: cannot load '{rom_path}': {e}");
                    std::process::exit(1);
                }
            }
            Err(e) => {
                eprintln!("error: cannot read '{rom_path}': {e}");
                std::process::exit(1);
            }
        }
        Self {
            nes,
            window: None,
            pixels: None,
            pad: InputState::default(),
        }
    }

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
        let attrs = Window::default_attributes()
            .with_title(format!("multyemu - {}", self.nes.name()))
            .with_inner_size(LogicalSize::new(
                BASE_WIDTH as f64 * SCALE,
                BASE_HEIGHT as f64 * SCALE,
            ))
            .with_resizable(true);
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let size = window.inner_size();
        let pixels = Pixels::new(
            BASE_WIDTH,
            BASE_HEIGHT,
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
                            self.nes.reset()
                        }
                        _ => {}
                    }
                }
                self.rebuild_pad(event.physical_key, down);
                self.nes.set_input(0, &self.pad);
            }
            WindowEvent::Resized(size) => {
                if let Some(pixels) = &mut self.pixels {
                    let _ = pixels.resize_surface(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                self.nes.run_frame();
                if let Some(pixels) = &mut self.pixels {
                    pixels
                        .frame_mut()
                        .copy_from_slice(&self.nes.frame().pixels);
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
        eprintln!("usage: multyemu <rom.nes>");
        std::process::exit(2);
    }

    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new(&args[1]);
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
