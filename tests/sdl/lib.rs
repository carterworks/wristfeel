//! The game in a window that waits for no clock. It types a movie at itself, or checks its input instead of playing.
//! The linker sends the calls to `SDL_SetWindowFullscreen` through here, to count them.

mod buttons;
mod cases;
mod controller;
mod keys;
mod machine;
mod pads;
mod typist;
mod unpaced;

use std::env;
use std::ffi::c_int;
use std::sync::atomic::{AtomicU32, Ordering};

use ristar_platform::window::{self, Window};
use ristar_window::answer_if_requested;
use sdl2_sys::SDL_Window;

use crate::unpaced::Unpaced;

unsafe extern "C" {
    fn __real_SDL_SetWindowFullscreen(window: *mut SDL_Window, flags: u32) -> c_int;
}

#[unsafe(no_mangle)]
extern "C" fn main() -> c_int {
    answer_if_requested();
    let game_window = Some(Box::new(Unpaced::closed()) as Box<dyn Window>);
    let words: Vec<String> = env::args().skip(1).collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["buttons"] => {
            window::put(game_window);
            buttons::check().into()
        }
        ["controller", error_log] => {
            window::put(game_window);
            controller::check(error_log).into()
        }
        _ => ristar_platform::play(game_window),
    }
}

static FULLSCREEN_CHANGES: AtomicU32 = AtomicU32::new(0);

/// # Safety
/// The window must be open.
#[unsafe(export_name = "__wrap_SDL_SetWindowFullscreen")]
unsafe extern "C" fn set_window_fullscreen(window: *mut SDL_Window, flags: u32) -> c_int {
    FULLSCREEN_CHANGES.fetch_add(1, Ordering::Relaxed);
    // SAFETY: the caller's window is open.
    unsafe { __real_SDL_SetWindowFullscreen(window, flags) }
}
