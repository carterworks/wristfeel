//! What the C that is not ported yet calls, as platform.h and run.h declare it.

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int, c_uint};
use std::mem::ManuallyDrop;
use std::ptr;
use std::slice;

use crate::audio_probe;
use crate::sdl::Picture;
use crate::window::{Notes, Window};

#[unsafe(export_name = "plat_interactive")]
static IS_INTERACTIVE: c_int = 1;

// Never dropped, because the C may still call these functions while the program exits.
thread_local! {
    static WINDOW: ManuallyDrop<RefCell<Window>> =
        const { ManuallyDrop::new(RefCell::new(Window::CLOSED)) };
}

fn with_window<T>(use_it: impl FnOnce(&mut Window) -> T) -> T {
    WINDOW.with(|window| use_it(&mut window.borrow_mut()))
}

#[unsafe(no_mangle)]
extern "C" fn plat_audio_probe_entry(_count: c_int, _arguments: *const *const c_char) {
    with_window(|window| window.can_probe_audio = true);
    audio_probe::answer_if_requested();
}

/// # Safety
/// `title` must be a string.
#[unsafe(no_mangle)]
unsafe extern "C" fn plat_init(title: *const c_char, scale: c_int) -> c_int {
    // SAFETY: the caller passes a string.
    let title = unsafe { CStr::from_ptr(title) };
    with_window(|window| window.open(title, scale)).into()
}

#[unsafe(no_mangle)]
extern "C" fn plat_shutdown() {
    with_window(Window::close);
}

/// # Safety
/// `pixels` must be null or hold a whole picture.
#[unsafe(no_mangle)]
unsafe extern "C" fn plat_present(pixels: *const u32, width: c_int, height: c_int) {
    // SAFETY: the caller passes null or a whole picture.
    let picture = unsafe { pixels.cast::<Picture>().as_ref() };
    if let Some(picture) = picture {
        with_window(|window| window.show(picture, width, height));
    }
}

#[unsafe(no_mangle)]
extern "C" fn plat_keep_keyboard(keep: c_int) {
    with_window(|window| window.keeps_keyboard = keep != 0);
}

#[unsafe(no_mangle)]
extern "C" fn plat_poll_pad(player: c_int) -> c_uint {
    with_window(|window| {
        window.handle_events();
        if player == 0 { window.buttons() } else { 0 }
    })
}

#[unsafe(no_mangle)]
extern "C" fn plat_quit_requested() -> c_int {
    with_window(|window| window.quit_reason.is_some()).into()
}

#[unsafe(no_mangle)]
extern "C" fn plat_quit_reason() -> *const c_char {
    with_window(|window| window.quit_reason.map_or(ptr::null(), CStr::as_ptr))
}

/// # Safety
/// `samples` must be null or hold `frames` pairs.
#[unsafe(no_mangle)]
unsafe extern "C" fn plat_audio_submit(samples: *const [i16; 2], frames: c_int) {
    if samples.is_null() || frames <= 0 {
        return;
    }
    // SAFETY: the caller passes that many pairs.
    let sound = unsafe { slice::from_raw_parts(samples, frames as usize) };
    with_window(|window| window.play(sound));
}

/// # Safety
/// `notes` must have room for them.
#[unsafe(no_mangle)]
unsafe extern "C" fn plat_take_frame_notes(notes: *mut Notes) {
    // SAFETY: the caller passes a place for them.
    unsafe { notes.write(with_window(Window::take_notes)) }
}

#[unsafe(no_mangle)]
extern "C" fn plat_pace_frame() {
    with_window(Window::end_frame);
}
