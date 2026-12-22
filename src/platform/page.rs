//! The browser page as the window: what worker.js offers the game.

use std::ffi::c_int;

use crate::abi::frames_done;
use crate::vdp_render::Picture;

mod imports {
    use std::ffi::c_int;

    #[link(wasm_import_module = "page")]
    unsafe extern "C" {
        pub fn present(pixels: *const u32, width: c_int, frame: u32);
        pub safe fn buttons(player: c_int, frame: u32) -> u32;
        pub fn play(samples: *const [i16; 2], count: usize);
        pub safe fn wants_to_quit() -> c_int;
        pub safe fn wait_for_next_frame();
        pub fn print(text: *const u8, length: usize);
        pub fn print_error(text: *const u8, length: usize);
        pub safe fn exit(status: c_int) -> !;
    }
}

pub use imports::{exit, wait_for_next_frame};

pub fn present(picture: &Picture) {
    let pixels = picture.pixels().as_flattened().as_ptr();
    // SAFETY: the page reads the lines that show, all of which the picture has.
    unsafe { imports::present(pixels, picture.width(), frames_done()) }
}

pub fn buttons(player: c_int) -> u32 {
    imports::buttons(player, frames_done())
}

pub fn play(samples: &[[i16; 2]]) {
    // SAFETY: the pointer and the count are those of the slice.
    unsafe { imports::play(samples.as_ptr(), samples.len()) }
}

pub fn quit_reason() -> Option<String> {
    let is_over = imports::wants_to_quit() != 0;
    is_over.then(|| "the page asked the game to quit".into())
}

pub fn close() {}

pub fn print(text: &str) {
    // SAFETY: the pointer and the length are those of a string.
    unsafe { imports::print(text.as_ptr(), text.len()) }
}

pub fn print_error(text: &str) {
    // SAFETY: the pointer and the length are those of a string.
    unsafe { imports::print_error(text.as_ptr(), text.len()) }
}
