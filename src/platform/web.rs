//! The browser page as the host of the game. The page calls the two exported functions.

use std::ffi::c_int;

use crate::m68k::Cpu;
use crate::vdp_render::Picture;
use crate::{abi, hashes, run, window};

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
        abi::print(&format!("{}\n", self.last_line));
    }
}

#[unsafe(no_mangle)]
extern "C" fn rom_buffer() -> *mut u8 {
    abi::rom_buffer()
}

#[unsafe(no_mangle)]
extern "C" fn start_game(rom_size: u32, frame_limit: u32, logs_frames: c_int) -> ! {
    abi::set_rom_size(rom_size);
    run::begin((logs_frames != 0).then(FrameLog::default), frame_limit);
    window::open(1, false);
    abi::start_console()
}

pub fn buttons(player: c_int) -> u32 {
    window::buttons(player)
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
    abi::exit_with(status)
}
