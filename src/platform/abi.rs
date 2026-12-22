//! What the C that is not ported yet calls. Each function goes when its last C caller does.

use std::cell::UnsafeCell;
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::slice;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::controllers::Controllers;
use crate::devices;
use crate::frame_clock::{FRAME_MCLK, FrameClock};
use crate::game::CPU;
use crate::sound::SoundBoard;
use crate::vdp::Vdp;
use crate::wav::WavWriter;

const EXIT_TRAP: c_int = 3;
const STDERR: c_int = 2;

unsafe extern "C" {
    static rom: [u8; 0x40_0000];
    static rom_size: u32;
    static ram: UnsafeCell<[u8; 0x1_0000]>;
    fn run_pad(port: c_int) -> c_uint;
    fn run_frame_done();
    fn session_note_trap(line: *const c_char);
    fn write(file: c_int, bytes: *const c_void, count: usize) -> isize;
    fn exit(status: c_int) -> !;
}

/// In the web page only Emscripten's own `write` and `exit` reach the player.
fn print_error(message: &str) {
    // SAFETY: the pointer and the length are those of a string.
    unsafe { write(STDERR, message.as_ptr().cast(), message.len()) };
}

/// Prints why the game cannot go on, and keeps it for the last line that the program prints.
pub fn announce_trap(line: &str) {
    print_error(&format!("{line}\n"));
    if let Ok(line) = CString::new(line) {
        // SAFETY: it copies the string.
        unsafe { session_note_trap(line.as_ptr()) }
    }
}

pub fn exit_after_trap() -> ! {
    // SAFETY: any thread may end the program.
    unsafe { exit(EXIT_TRAP) }
}

pub fn stop(line: &str) -> ! {
    announce_trap(line);
    exit_after_trap()
}

/// Made at its first use, when the ROM is loaded.
static BOARD: LazyLock<Mutex<SoundBoard>> = LazyLock::new(|| {
    // SAFETY: the ROM is loaded once, before anything plays, and never changes after that.
    let image = unsafe { &rom[..rom_size as usize] };
    Mutex::new(SoundBoard::new(image))
});

pub fn board() -> MutexGuard<'static, SoundBoard> {
    BOARD.lock().unwrap_or_else(PoisonError::into_inner)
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

/// Master clocks since the start of the frame.
pub fn cpu_time() -> i64 {
    CPU.cycles.get()
}

/// Lets time pass without the CPU, up to `time`.
pub fn hold_cpu_until(time: i64) {
    CPU.cycles.set(CPU.cycles.get().max(time));
}

#[unsafe(export_name = "hw_frame")]
pub static FRAMES_DONE: AtomicU32 = AtomicU32::new(0);

/// Master clocks since the start of the first frame.
pub fn time() -> i64 {
    i64::from(FRAMES_DONE.load(Ordering::Relaxed)) * FRAME_MCLK + cpu_time()
}

static CONTROLLERS: Mutex<Controllers> = Mutex::new(Controllers::RESET);

pub fn controllers() -> MutexGuard<'static, Controllers> {
    CONTROLLERS.lock().unwrap_or_else(PoisonError::into_inner)
}

#[unsafe(no_mangle)]
extern "C" fn io_read8(address: u32) -> u8 {
    devices::read_byte(address)
}

#[unsafe(no_mangle)]
extern "C" fn io_read16(address: u32) -> u16 {
    devices::read_word(address)
}

#[unsafe(no_mangle)]
extern "C" fn io_write8(address: u32, value: u8) {
    devices::write_byte(address, value);
}

#[unsafe(no_mangle)]
extern "C" fn io_write16(address: u32, value: u16) {
    devices::write_word(address, value);
}

static CLOCK: Mutex<FrameClock> = Mutex::new(FrameClock::RESET);

fn clock() -> MutexGuard<'static, FrameClock> {
    CLOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn interrupt_level_changed() {
    clock().note_stale_interrupt_level();
}

pub fn refresh_interrupt_level() {
    let level = with_vdp(|vdp| vdp.interrupt_level());
    CPU.irq.set(level);
}

pub fn read_pads() {
    for port in 0..2 {
        // SAFETY: it only reads the player's input.
        let buttons = unsafe { run_pad(port) };
        controllers().buttons[port as usize] = buttons as u8;
    }
}

pub fn finish_frame() {
    // SAFETY: it reads the picture and the RAM while nothing here borrows them.
    unsafe { run_frame_done() }
}

#[unsafe(no_mangle)]
extern "C" fn hw_reset() {
    with_vdp(|vdp| *vdp = Vdp::RESET);
    *controllers() = Controllers::RESET;
    board().reset();
    // SAFETY: the game runs on one thread, and it is not running yet.
    unsafe { (*ram.get()).fill(0) }
    clock().reset();
}

#[unsafe(export_name = "hw_sync")]
pub extern "C" fn catch_up() {
    clock().catch_up();
}

pub fn acknowledge_interrupt() {
    with_vdp(Vdp::acknowledge_interrupt);
    refresh_interrupt_level();
}

/// Reads the word at an even address, as the 68000 would.
pub fn read_bus_word(address: u32) -> u16 {
    let word_at = |memory: &[u8], place: usize| {
        let byte = |place| memory.get(place).copied().unwrap_or(0xFF);
        u16::from_be_bytes([byte(place), byte(place + 1)])
    };
    let address = address & 0xFF_FFFF;
    match address {
        // SAFETY: the ROM is loaded once and never changes after that.
        ..0x40_0000 => word_at(unsafe { &rom[..rom_size as usize] }, address as usize),
        0x40_0000..0xA0_0000 => 0xFFFF,
        0xA0_0000..0xE0_0000 => devices::read_word(address),
        // SAFETY: the game runs on one thread, and nothing writes the RAM during this read.
        _ => word_at(unsafe { &*ram.get() }, (address & 0xFFFF) as usize),
    }
}

pub fn read_long(address: u32) -> u32 {
    u32::from(read_bus_word(address)) << 16 | u32::from(read_bus_word(address.wrapping_add(2)))
}

pub fn write_bus_word(address: u32, value: u16) {
    let address = address & 0xFF_FFFF;
    if address >= 0xE0_0000 {
        let place = (address & 0xFFFF) as usize;
        // SAFETY: the game runs on one thread, and nothing borrows the RAM during this write.
        unsafe { (&mut *ram.get())[place..place + 2].copy_from_slice(&value.to_be_bytes()) }
    } else if address >= 0xA0_0000 {
        devices::write_word(address, value);
    }
}

pub fn write_long(address: u32, value: u32) {
    write_bus_word(address, (value >> 16) as u16);
    write_bus_word(address.wrapping_add(2), value as u16);
}

/// C reads the picture as `struct vdp` until the last C reader is ported.
#[unsafe(export_name = "vdp")]
static mut VDP: Vdp = Vdp::RESET;

pub fn with_vdp<T>(use_it: impl FnOnce(&mut Vdp) -> T) -> T {
    // SAFETY: the game runs on one thread, and nothing the chip calls reaches the chip again.
    use_it(unsafe { (&raw mut VDP).as_mut_unchecked() })
}

#[unsafe(no_mangle)]
extern "C" fn vdp_display_width() -> c_int {
    with_vdp(|vdp| vdp.picture.width())
}
