//! What the C that is not ported yet calls. Each function goes when its last C caller does.

use std::cell::UnsafeCell;
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::slice;
use std::sync::atomic::AtomicU32;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::frame_clock::FrameClock;
use crate::sound::SoundBoard;
use crate::vdp::Vdp;
use crate::wav::WavWriter;

const EXIT_TRAP: c_int = 3;
const STDERR: c_int = 2;

unsafe extern "C" {
    static rom: [u8; 0x40_0000];
    static rom_size: u32;
    static ram: UnsafeCell<[u8; 0x1_0000]>;
    static mut g_cpu: Cpu;
    fn io_read16(address: u32) -> u16;
    fn io_reset();
    fn io_set_pad(port: c_int, buttons: c_uint);
    fn run_pad(port: c_int) -> c_uint;
    fn run_frame_done();
    fn write(file: c_int, bytes: *const c_void, count: usize) -> isize;
    fn exit(status: c_int) -> !;
}

/// The start of `struct cpu` in m68k.h.
#[repr(C)]
pub struct Cpu {
    _registers: [u32; 18],
    _flags: [u8; 7],
    pub irq: u8,
    pub cycles: i64,
    pub cycle_end: i64,
    _pending: i64,
    pub refresh_deadline: i64,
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

pub fn with_cpu<T>(use_it: impl FnOnce(&mut Cpu) -> T) -> T {
    // SAFETY: the game runs on one thread, and the callers only change fields.
    use_it(unsafe { (&raw mut g_cpu).as_mut_unchecked() })
}

/// Master clocks since the start of the frame.
pub fn cpu_time() -> i64 {
    with_cpu(|cpu| cpu.cycles)
}

/// Lets time pass without the CPU, up to `time`.
pub fn hold_cpu_until(time: i64) {
    with_cpu(|cpu| cpu.cycles = cpu.cycles.max(time));
}

#[unsafe(export_name = "hw_frame")]
pub static FRAMES_DONE: AtomicU32 = AtomicU32::new(0);

static CLOCK: Mutex<FrameClock> = Mutex::new(FrameClock::RESET);

fn clock() -> MutexGuard<'static, FrameClock> {
    CLOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn interrupt_level_changed() {
    clock().note_stale_interrupt_level();
}

pub fn refresh_interrupt_level() {
    let level = with_vdp(|vdp| vdp.interrupt_level());
    with_cpu(|cpu| cpu.irq = level);
}

pub fn read_pads() {
    for port in 0..2 {
        // SAFETY: these only read the player's input and keep it.
        unsafe { io_set_pad(port, run_pad(port)) }
    }
}

pub fn finish_frame() {
    // SAFETY: it reads the picture and the RAM while nothing here borrows them.
    unsafe { run_frame_done() }
}

#[unsafe(no_mangle)]
extern "C" fn hw_reset() {
    with_vdp(|vdp| *vdp = Vdp::RESET);
    // SAFETY: the game runs on one thread, and it is not running yet.
    unsafe {
        io_reset();
        (*ram.get()).fill(0);
    }
    clock().reset();
}

#[unsafe(no_mangle)]
extern "C" fn hw_sync() {
    clock().catch_up();
}

#[unsafe(no_mangle)]
extern "C" fn hw_irq_ack() {
    with_vdp(Vdp::acknowledge_interrupt);
    refresh_interrupt_level();
}

/// Reads the word at an even address, as the 68000 would.
pub fn read_bus_word(address: u32) -> u16 {
    let word_at = |memory: &[u8], place: usize| {
        let byte = |place| memory.get(place).copied().unwrap_or(0xFF);
        u16::from_be_bytes([byte(place), byte(place + 1)])
    };
    match address {
        // SAFETY: the ROM is loaded once and never changes after that.
        ..0x40_0000 => word_at(unsafe { &rom[..rom_size as usize] }, address as usize),
        0x40_0000..0xA0_0000 => 0xFFFF,
        // SAFETY: the devices behind these addresses do not reach the graphics chip.
        0xA0_0000..0xE0_0000 => unsafe { io_read16(address) },
        // SAFETY: the game runs on one thread, and nothing writes the RAM during this read.
        _ => word_at(unsafe { &*ram.get() }, (address & 0xFFFF) as usize),
    }
}

/// C reads the picture as `struct vdp` until the last C reader is ported.
#[unsafe(export_name = "vdp")]
static mut VDP: Vdp = Vdp::RESET;

pub fn with_vdp<T>(use_it: impl FnOnce(&mut Vdp) -> T) -> T {
    // SAFETY: the game runs on one thread, and nothing the chip calls reaches the chip again.
    use_it(unsafe { (&raw mut VDP).as_mut_unchecked() })
}

#[unsafe(no_mangle)]
extern "C" fn vdp_write_ctrl(value: u16) {
    with_vdp(|vdp| vdp.write_control(value));
}

#[unsafe(no_mangle)]
extern "C" fn vdp_write_data(value: u16) {
    with_vdp(|vdp| vdp.write_data(value));
}

#[unsafe(no_mangle)]
extern "C" fn vdp_read_data() -> u16 {
    with_vdp(|vdp| vdp.read_data())
}

#[unsafe(no_mangle)]
extern "C" fn vdp_read_status() -> u16 {
    with_vdp(|vdp| vdp.read_status())
}

#[unsafe(no_mangle)]
extern "C" fn vdp_read_hv() -> u16 {
    with_vdp(|vdp| vdp.read_counters())
}

#[unsafe(no_mangle)]
extern "C" fn vdp_display_width() -> c_int {
    with_vdp(|vdp| vdp.picture.width())
}
