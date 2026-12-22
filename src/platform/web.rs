//! The browser page as the host of the game..

use std::alloc::{self, Layout};
use std::ffi::c_int;
use std::sync::OnceLock;
use std::{panic, ptr, slice};

use crate::cpu::Cpu;
use crate::game::Entry;
use crate::vdp_render::Picture;
use crate::z80::DriverImage;
use crate::{abi, bus, hashes, run, window};

pub use crate::window::{buttons, exit as end_program, print_error};

/// Prints its last line at the end, which the page's tests read.
#[derive(Default)]
pub struct FrameLog {
    last_line: String,
}

impl FrameLog {
    pub fn record(&mut self, frame: u32, picture: &Picture, ram: &[u8]) {
        self.last_line = hashes::line(frame, picture, ram);
    }

    pub fn finish(self) {
        window::print(&self.last_line);
    }
}

#[unsafe(no_mangle)]
extern "C" fn rom_buffer() -> *mut u8 {
    bus::rom_buffer()
}

/// What the translated game, a module of its own, defines for the platform.
struct Game {
    entries: &'static [Entry],
    uninterruptible: &'static [u32],
    driver: &'static DriverImage,
}

// SAFETY: the page runs the game on one thread, and nothing changes these.
unsafe impl Sync for Game {}
// SAFETY: as above.
unsafe impl Send for Game {}

static GAME: OnceLock<Game> = OnceLock::new();

fn game() -> &'static Game {
    let game = GAME.get();
    game.unwrap_or_else(|| abi::stop("the page started no game"))
}

pub fn entries() -> &'static [Entry] {
    game().entries
}

pub fn uninterruptible() -> &'static [u32] {
    game().uninterruptible
}

pub fn driver() -> &'static DriverImage {
    game().driver
}

/// Memory for the constants of the translated game. Null if there is none.
#[unsafe(no_mangle)]
extern "C" fn game_memory(size: usize, align: usize) -> *mut u8 {
    match Layout::from_size_align(size.max(1), align) {
        // SAFETY: the size is not 0.
        Ok(layout) => unsafe { alloc::alloc_zeroed(layout) },
        Err(_) => ptr::null_mut(),
    }
}

/// # Safety
/// Every address must be what the translated game exports under that name.
#[unsafe(no_mangle)]
unsafe extern "C" fn load_game(
    entries: *const Entry,
    entry_count: *const u32,
    uninterruptible: *const u32,
    uninterruptible_count: *const u32,
    driver: *const DriverImage,
) {
    // SAFETY: the translator writes each list and its length together, and the game module stays loaded.
    let game = unsafe {
        Game {
            entries: slice::from_raw_parts(entries, *entry_count as usize),
            uninterruptible: slice::from_raw_parts(
                uninterruptible,
                *uninterruptible_count as usize,
            ),
            driver: &*driver,
        }
    };
    GAME.get_or_init(|| game);
}

#[unsafe(no_mangle)]
extern "C" fn start_game(rom_size: u32, frame_limit: u32, logs_frames: c_int) -> ! {
    panic::set_hook(Box::new(|problem| print_error(&problem.to_string())));
    bus::set_rom_size(rom_size);
    run::begin((logs_frames != 0).then(FrameLog::default), frame_limit);
    abi::start_console()
}

pub fn record_sound(_samples: &[[i16; 2]]) {}

pub fn before_wait(_frame: u32) {}

pub fn after_wait(_frames: u32) {}

pub fn quit_signal(_frames: u32) -> Option<(i32, String)> {
    None
}

pub fn note_jump(_from: u32, _to: u32, _kind: u8) {}

pub fn note_trap(_line: &str) {}

pub fn write_trap_report(_cpu: &Cpu, _line: &str) {}

pub fn exit(status: i32, _reason: &str) -> ! {
    end_program(status)
}
