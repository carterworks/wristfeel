//! Linked into the real game, whose `main`, `plat_pace_frame` and `SDL_SetWindowFullscreen` the linker sends
//! here instead. The game then plays as fast as it can, and types a movie at itself, or checks its input.

mod buttons;
mod cases;
mod controller;
mod keys;
mod machine;
mod pads;
mod typist;

use std::env;
use std::ffi::{c_char, c_int};
use std::sync::atomic::{AtomicU32, Ordering};

use ristar_window as _;
use sdl2_sys::SDL_Window;

unsafe extern "C" {
    fn __real_main(count: c_int, arguments: *const *const c_char) -> c_int;
    fn __real_SDL_SetWindowFullscreen(window: *mut SDL_Window, flags: u32) -> c_int;
}

/// # Safety
/// The arguments must be those of the program.
#[unsafe(no_mangle)]
unsafe extern "C" fn __wrap_main(count: c_int, arguments: *const *const c_char) -> c_int {
    let words: Vec<String> = env::args().skip(1).collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["buttons"] => buttons::check().into(),
        ["controller", error_log] => controller::check(error_log).into(),
        // SAFETY: these are the program's own arguments.
        _ => unsafe { __real_main(count, arguments) },
    }
}

#[unsafe(no_mangle)]
extern "C" fn __wrap_plat_pace_frame() {
    typist::type_next_frame();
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
