//! The game in a window. Two Rust libraries cannot be linked into one program, so this one holds all the Rust.

use ristar_window::{SdlWindow, answer_if_requested};

#[unsafe(no_mangle)]
extern "C" fn main() -> ! {
    answer_if_requested();
    ristar_platform::play(Some(Box::new(SdlWindow::closed())))
}
