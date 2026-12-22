//! The game's window, sound device, keyboard and controllers on a desktop.

mod abi;
mod audio_probe;
mod buttons;
mod controllers;
mod keyboard;
mod os;
mod pacing;
mod sdl;
mod sound;
mod window;

// Its functions are for the C that is linked beside this library.
use ristar_platform as _;
