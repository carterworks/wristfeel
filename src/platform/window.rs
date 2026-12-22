//! What shows and plays the game and reads the player, if anything does.

use std::cell::RefCell;

use crate::frame_times::FrameNotes;
use crate::game::OneThread;
use crate::vdp_render::Picture;

pub trait Window {
    /// Says what went wrong before it returns false.
    fn open(&mut self, scale: i32, keeps_keyboard: bool) -> bool;
    fn close(&mut self);
    fn present(&mut self, picture: &Picture);
    fn buttons(&mut self, player: i32) -> u32;
    fn quit_reason(&self) -> Option<&'static str>;
    fn play(&mut self, samples: &[[i16; 2]]);
    fn wait_for_next_frame(&mut self);
    /// What it did since the last call.
    fn take_notes(&mut self) -> FrameNotes;
}

static WINDOW: OneThread<RefCell<Option<Box<dyn Window>>>> = OneThread::new(RefCell::new(None));

fn with_window<T: Default>(use_it: impl FnOnce(&mut (dyn Window + 'static)) -> T) -> T {
    let mut window = WINDOW.borrow_mut();
    window.as_deref_mut().map(use_it).unwrap_or_default()
}

pub fn put(window: Option<Box<dyn Window>>) {
    *WINDOW.borrow_mut() = window;
}

/// Whether a player sits in front of it.
pub fn is_there() -> bool {
    WINDOW.borrow().is_some()
}

pub fn open(scale: i32, keeps_keyboard: bool) -> bool {
    let mut window = WINDOW.borrow_mut();
    let window = window.as_deref_mut();
    window.is_none_or(|window| window.open(scale, keeps_keyboard))
}

pub fn close() {
    with_window(Window::close);
}

pub fn present(picture: &Picture) {
    with_window(|window| window.present(picture));
}

pub fn buttons(player: i32) -> u32 {
    with_window(|window| window.buttons(player))
}

pub fn quit_reason() -> Option<String> {
    with_window(|window| window.quit_reason()).map(Into::into)
}

pub fn play(samples: &[[i16; 2]]) {
    with_window(|window| window.play(samples));
}

pub fn wait_for_next_frame() {
    with_window(|window| window.wait_for_next_frame());
}

pub fn take_notes() -> FrameNotes {
    with_window(|window| window.take_notes())
}
