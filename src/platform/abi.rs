//! What the C that is not ported yet calls. Each function goes when its last C caller does.

use std::cell::UnsafeCell;
use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::controllers::Controllers;
use crate::devices;
use crate::frame_clock::{FRAME_MCLK, FrameClock};
use crate::game::{CPU, OneThread};
use crate::host;
use crate::run;
use crate::sound::SoundBoard;
use crate::vdp::Vdp;

const EXIT_TRAP: c_int = 3;
#[cfg(target_family = "wasm")]
const STDOUT: c_int = 1;
const STDERR: c_int = 2;

const ROM_MAX: usize = 0x40_0000;
const RAM_BYTES: usize = 0x1_0000;

#[unsafe(export_name = "rom")]
static ROM: OneThread<UnsafeCell<[u8; ROM_MAX]>> = OneThread::new(UnsafeCell::new([0; ROM_MAX]));
#[unsafe(export_name = "rom_size")]
static ROM_SIZE: AtomicU32 = AtomicU32::new(0);
#[unsafe(export_name = "ram")]
static RAM: OneThread<UnsafeCell<[u8; RAM_BYTES]>> =
    OneThread::new(UnsafeCell::new([0; RAM_BYTES]));

/// Loads the cartridge. What does not fit its address range is left out.
#[cfg(not(target_family = "wasm"))]
pub fn load_rom(image: &[u8]) {
    let size = image.len().min(ROM_MAX);
    // SAFETY: nothing has read the ROM yet, and the program has one thread.
    unsafe { (&mut *ROM.get())[..size].copy_from_slice(&image[..size]) }
    set_rom_size(size as u32);
}

/// Where the page puts the cartridge before it starts the game.
#[cfg(target_family = "wasm")]
pub fn rom_buffer() -> *mut u8 {
    ROM.get().cast()
}

pub fn set_rom_size(size: u32) {
    ROM_SIZE.store(size.min(ROM_MAX as u32), Ordering::Relaxed);
}

fn rom() -> &'static [u8] {
    let size = ROM_SIZE.load(Ordering::Relaxed) as usize;
    // SAFETY: the ROM is loaded once, before anything reads it, and never changes after that.
    unsafe { &(&*ROM.get())[..size] }
}

pub fn with_ram<T>(use_it: impl FnOnce(&[u8; RAM_BYTES]) -> T) -> T {
    // SAFETY: the game runs on one thread, and it does not run while this reads its RAM.
    use_it(unsafe { &*RAM.get() })
}

fn with_ram_mut(use_it: impl FnOnce(&mut [u8; RAM_BYTES])) {
    // SAFETY: the game runs on one thread, and it does not run while this changes its RAM.
    use_it(unsafe { &mut *RAM.get() });
}

unsafe extern "C" {
    fn write(file: c_int, bytes: *const c_void, count: usize) -> isize;
    fn exit(status: c_int) -> !;
}

/// In the web page only Emscripten's own `write` and `exit` reach the player.
fn write_to(file: c_int, message: &str) {
    // SAFETY: the pointer and the length are those of a string.
    unsafe { write(file, message.as_ptr().cast(), message.len()) };
}

#[cfg(target_family = "wasm")]
pub fn print(message: &str) {
    write_to(STDOUT, message);
}

/// Prints why the game cannot go on, and keeps it for the last line that the program prints.
pub fn announce_trap(line: &str) {
    write_to(STDERR, &format!("{line}\n"));
    host::note_trap(line);
}

pub fn exit_with(status: i32) -> ! {
    // SAFETY: any thread may end the program.
    unsafe { exit(status) }
}

/// Without the exit handlers, which a signal handler must not run.
#[cfg(not(target_family = "wasm"))]
pub fn exit_now(status: i32) -> ! {
    // SAFETY: any thread may end the program.
    unsafe { libc::_exit(status) }
}

/// Without the lock and buffer of `std::io::stderr`, which a signal may have interrupted.
#[cfg(not(target_family = "wasm"))]
pub struct StandardError;

#[cfg(not(target_family = "wasm"))]
impl std::io::Write for StandardError {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        // SAFETY: the pointer and the length are those of a slice.
        let count = unsafe { write(STDERR, bytes.as_ptr().cast(), bytes.len()) };
        usize::try_from(count).map_err(|_| std::io::Error::last_os_error())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub fn exit_after_trap() -> ! {
    run::finish_log();
    exit_with(EXIT_TRAP)
}

pub fn stop(line: &str) -> ! {
    announce_trap(line);
    exit_after_trap()
}

/// Made at its first use, when the ROM is loaded.
static BOARD: LazyLock<Mutex<SoundBoard>> = LazyLock::new(|| Mutex::new(SoundBoard::new(rom())));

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
        let buttons = host::buttons(port);
        controllers().buttons[port as usize] = buttons as u8;
    }
}

#[unsafe(no_mangle)]
extern "C" fn hw_reset() {
    with_vdp(|vdp| *vdp = Vdp::RESET);
    *controllers() = Controllers::RESET;
    board().reset();
    with_ram_mut(|ram| ram.fill(0));
    clock().reset();
}

#[unsafe(export_name = "hw_sync")]
pub extern "C" fn catch_up() {
    clock().catch_up();
}

pub fn start_console() -> ! {
    hw_reset();
    CPU.start()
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
        ..0x40_0000 => word_at(rom(), address as usize),
        0x40_0000..0xA0_0000 => 0xFFFF,
        0xA0_0000..0xE0_0000 => devices::read_word(address),
        _ => with_ram(|ram| word_at(ram, (address & 0xFFFF) as usize)),
    }
}

pub fn read_long(address: u32) -> u32 {
    u32::from(read_bus_word(address)) << 16 | u32::from(read_bus_word(address.wrapping_add(2)))
}

pub fn write_bus_word(address: u32, value: u16) {
    let address = address & 0xFF_FFFF;
    if address >= 0xE0_0000 {
        let place = (address & 0xFFFF) as usize;
        with_ram_mut(|ram| ram[place..place + 2].copy_from_slice(&value.to_be_bytes()));
    } else if address >= 0xA0_0000 {
        devices::write_word(address, value);
    }
}

pub fn write_long(address: u32, value: u32) {
    write_bus_word(address, (value >> 16) as u16);
    write_bus_word(address.wrapping_add(2), value as u16);
}

static mut VDP: Vdp = Vdp::RESET;

pub fn with_vdp<T>(use_it: impl FnOnce(&mut Vdp) -> T) -> T {
    // SAFETY: the game runs on one thread, and nothing the chip calls reaches the chip again.
    use_it(unsafe { (&raw mut VDP).as_mut_unchecked() })
}
