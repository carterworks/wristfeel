//! What the C that is not ported yet calls. Each function goes when its last C caller does.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::slice;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::sound::SoundBoard;
use crate::vdp_render::Picture;
use crate::wav::WavWriter;

const EXIT_TRAP: c_int = 3;
const STDERR: c_int = 2;

unsafe extern "C" {
    static rom: [u8; 0x40_0000];
    static rom_size: u32;
    #[link_name = "vdp"]
    static mut VDP: Picture;
    fn write(file: c_int, bytes: *const c_void, count: usize) -> isize;
    fn exit(status: c_int) -> !;
}

/// Ends the program. In the web page only Emscripten's own `write` and `exit` reach the player.
pub fn stop(message: &str) -> ! {
    // SAFETY: the pointer and the length are those of a string.
    unsafe {
        write(STDERR, message.as_ptr().cast(), message.len());
        exit(EXIT_TRAP)
    }
}

/// Made at its first use, when the ROM is loaded.
static BOARD: LazyLock<Mutex<SoundBoard>> = LazyLock::new(|| {
    // SAFETY: the ROM is loaded once, before anything plays, and never changes after that.
    let image = unsafe { &rom[..rom_size as usize] };
    Mutex::new(SoundBoard::new(image))
});

fn board() -> MutexGuard<'static, SoundBoard> {
    BOARD.lock().unwrap_or_else(PoisonError::into_inner)
}

#[unsafe(no_mangle)]
extern "C" fn sound_reset() {
    board().reset();
}

#[unsafe(no_mangle)]
extern "C" fn sound_bus_request(requested: bool, time: i64) {
    board().request_bus(requested, time);
}

#[unsafe(no_mangle)]
extern "C" fn sound_reset_line(released: bool, time: i64) {
    board().release_reset(released, time);
}

#[unsafe(no_mangle)]
extern "C" fn sound_bus_granted() -> bool {
    board().is_bus_granted()
}

#[unsafe(no_mangle)]
extern "C" fn sound_m68k_read(address: u16, time: i64) -> u8 {
    board().read_from_68000(address, time)
}

#[unsafe(no_mangle)]
extern "C" fn sound_m68k_write(address: u16, value: u8, time: i64) {
    board().write_from_68000(address, value, time);
}

#[unsafe(no_mangle)]
extern "C" fn sound_psg_write(value: u8, time: i64) {
    board().write_psg(value, time);
}

/// # Safety
/// `out` must hold `frames` pairs of samples.
#[unsafe(no_mangle)]
unsafe extern "C" fn sound_frame_end(end: i64, out: *mut [i16; 2], frames: usize) -> usize {
    // SAFETY: the caller passes an array of `frames` pairs.
    let out = unsafe { slice::from_raw_parts_mut(out, frames) };
    board().end_frame(end, out)
}

/// # Safety
/// `path` must be a string.
#[unsafe(no_mangle)]
unsafe extern "C" fn sound_wav_open(path: *const c_char) -> bool {
    // SAFETY: the caller passes a string.
    let path = unsafe { CStr::from_ptr(path) }.to_str().ok();
    let wav = path.and_then(|path| WavWriter::create(path.as_ref()).ok());
    let Some(wav) = wav else {
        return false;
    };
    board().record(wav);
    true
}

#[unsafe(no_mangle)]
extern "C" fn sound_wav_close() {
    board().stop_recording();
}

/// # Safety
/// The translated driver passes on the board it was started with.
#[unsafe(no_mangle)]
unsafe extern "C" fn z80_read8(board: *mut SoundBoard, address: u16) -> u8 {
    // SAFETY: nothing else uses the board while the driver runs.
    unsafe { &mut *board }.read_from_z80(address)
}

/// # Safety
/// The translated driver passes on the board it was started with.
#[unsafe(no_mangle)]
unsafe extern "C" fn z80_write8(board: *mut SoundBoard, address: u16, value: u8) {
    // SAFETY: nothing else uses the board while the driver runs.
    unsafe { &mut *board }.write_from_z80(address, value);
}

/// # Safety
/// The translated driver passes on the board it was started with.
#[unsafe(no_mangle)]
unsafe extern "C" fn z80_untranslated(board: *mut SoundBoard) -> ! {
    // SAFETY: nothing else uses the board while the driver runs.
    unsafe { &*board }.stop_at_untranslated_address()
}

fn with_picture<T>(use_it: impl FnOnce(&mut Picture) -> T) -> T {
    // SAFETY: the game runs on one thread, and drawing calls nothing that could reach the chip again.
    use_it(unsafe { (&raw mut VDP).as_mut_unchecked() })
}

#[unsafe(no_mangle)]
extern "C" fn vdp_display_width() -> c_int {
    with_picture(|picture| picture.width())
}

#[unsafe(no_mangle)]
extern "C" fn vdp_render_line(line: c_int) {
    with_picture(|picture| picture.draw_line(line));
}

#[unsafe(no_mangle)]
extern "C" fn vdp_recolour_row(line: c_int) {
    with_picture(|picture| picture.recolour_line(line));
}
