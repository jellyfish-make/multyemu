//! Shared traits and types for multyemu console modules.
//!
//! Every console module implements [`Emulator`] so the front-end (and any
//! future headless runner, WASM target or test harness) can drive it without
//! knowing which machine is emulated.

/// A video frame in RGBA8 format, one pixel per 4 bytes, row-major.
#[derive(Debug, Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Frame {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width * height * 4) as usize],
        }
    }
}

/// Controller / joypad state. Buttons are `true` when pressed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InputState {
    pub a: bool,
    pub b: bool,
    pub select: bool,
    pub start: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
}

/// The contract every console module implements.
///
/// The trait is object-safe so front-ends can hold `Box<dyn Emulator>` and
/// select the machine at runtime.
pub trait Emulator {
    /// The short name of the emulated machine, e.g. `"NES"`.
    fn name(&self) -> &'static str;

    /// Load a cartridge / ROM image from its raw file bytes.
    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String>;

    /// Power-cycle the machine (ROM, if loaded, stays inserted).
    fn reset(&mut self);

    /// Emulate exactly one video frame (one vblank period).
    fn run_frame(&mut self);

    /// The frame produced by the last [`Emulator::run_frame`] call.
    fn frame(&self) -> &Frame;

    /// Audio samples (mono f32, -1.0..=1.0) produced by the last frame.
    /// Empty for modules without sound yet.
    fn audio_samples(&self) -> &[f32];

    /// Update the controller state for the given player (0-based).
    fn set_input(&mut self, player: usize, pad: &InputState);

    /// `true` when the core stopped on the first instruction it cannot
    /// execute yet (the project's identifiable stop point). The front-end
    /// shows it in the window title; `reset` clears it.
    fn halted(&self) -> bool {
        false
    }
}
