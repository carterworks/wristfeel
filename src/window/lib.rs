//! The game's window, sound device, keyboard and controllers on a desktop.

mod audio_probe;
mod buttons;
mod controllers;
mod keyboard;
mod os;
mod pacing;
mod sdl;
mod sound;
mod window;

pub use audio_probe::answer_if_requested;
pub use window::SdlWindow;
