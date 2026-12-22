//! The window, the browser page, or nothing: whatever shows and plays the game and reads the player.

use std::ffi::{CStr, c_char, c_int, c_uint};

use crate::vdp_render::{Picture, VISIBLE_LINES};

unsafe extern "C" {
    fn plat_init(title: *const c_char, scale: c_int) -> c_int;
    fn plat_shutdown();
    fn plat_present(pixels: *const u32, width: c_int, height: c_int);
    fn plat_poll_pad(player: c_int) -> c_uint;
    fn plat_quit_requested() -> c_int;
    fn plat_quit_reason() -> *const c_char;
    fn plat_keep_keyboard(keep: c_int);
    fn plat_audio_submit(samples: *const [i16; 2], count: c_int);
    fn plat_pace_frame();
}

pub fn open(scale: i32, keeps_keyboard: bool) -> bool {
    // SAFETY: the title is a string that lives for ever.
    unsafe {
        plat_keep_keyboard(keeps_keyboard.into());
        plat_init(c"Ristar".as_ptr(), scale) != 0
    }
}

pub fn close() {
    // SAFETY: closing twice, or before opening, does nothing.
    unsafe { plat_shutdown() }
}

pub fn present(picture: &Picture) {
    let pixels = picture.pixels().as_flattened().as_ptr();
    // SAFETY: the picture has a whole row of memory for each line it shows.
    unsafe { plat_present(pixels, picture.width(), VISIBLE_LINES as c_int) }
}

pub fn buttons(player: c_int) -> u32 {
    // SAFETY: it only reads the player's input.
    unsafe { plat_poll_pad(player) }
}

pub fn quit_reason() -> Option<String> {
    // SAFETY: the reason is null or a string that nothing changes while it is copied.
    unsafe {
        if plat_quit_requested() == 0 {
            return None;
        }
        let reason = plat_quit_reason();
        if reason.is_null() {
            return Some("quit requested".into());
        }
        Some(CStr::from_ptr(reason).to_string_lossy().into_owned())
    }
}

pub fn play(samples: &[[i16; 2]]) {
    // SAFETY: the pointer and the count are those of the slice.
    unsafe { plat_audio_submit(samples.as_ptr(), samples.len() as c_int) }
}

pub fn wait_for_next_frame() {
    // SAFETY: it only waits.
    unsafe { plat_pace_frame() }
}
