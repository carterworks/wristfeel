//! The parts of the console, and the functions that the translated game calls.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::bus;
use crate::controllers::Controllers;
use crate::devices;
use crate::frame_clock::{FRAME_MCLK, FrameClock};
use crate::game::CPU;
use crate::host;
use crate::run;
use crate::sound::SoundBoard;
use crate::vdp::Vdp;

const EXIT_TRAP: i32 = 3;

/// Prints why the game cannot go on, and keeps it for the last line that the program prints.
pub fn announce_trap(line: &str) {
    host::print_error(line);
    host::note_trap(line);
}

pub fn exit_after_trap() -> ! {
    run::finish_log();
    host::end_program(EXIT_TRAP)
}

pub fn stop(line: &str) -> ! {
    announce_trap(line);
    exit_after_trap()
}

/// Made at its first use, when the ROM is loaded.
static BOARD: LazyLock<Mutex<SoundBoard>> =
    LazyLock::new(|| Mutex::new(SoundBoard::new(bus::rom_image())));

pub fn board() -> MutexGuard<'static, SoundBoard> {
    BOARD.lock().unwrap_or_else(PoisonError::into_inner)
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

pub(crate) static FRAMES_DONE: AtomicU32 = AtomicU32::new(0);

pub fn frames_done() -> u32 {
    FRAMES_DONE.load(Ordering::Relaxed)
}

/// Master clocks since the start of the first frame.
pub fn time() -> i64 {
    i64::from(frames_done()) * FRAME_MCLK + cpu_time()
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
        let buttons = host::buttons(port);
        controllers().buttons[port as usize] = buttons as u8;
    }
}

pub fn reset_console() {
    with_vdp(|vdp| *vdp = Vdp::RESET);
    *controllers() = Controllers::RESET;
    board().reset();
    bus::clear_ram();
    clock().reset();
}

pub fn catch_up() {
    clock().catch_up();
}

pub fn start_console() -> ! {
    reset_console();
    CPU.start()
}

pub fn acknowledge_interrupt() {
    with_vdp(Vdp::acknowledge_interrupt);
    refresh_interrupt_level();
}

static mut VDP: Vdp = Vdp::RESET;

pub fn with_vdp<T>(use_it: impl FnOnce(&mut Vdp) -> T) -> T {
    // SAFETY: the game runs on one thread, and nothing the chip calls reaches the chip again.
    use_it(unsafe { (&raw mut VDP).as_mut_unchecked() })
}
