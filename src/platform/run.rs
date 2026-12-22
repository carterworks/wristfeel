//! What happens around the game once a frame, and when the run ends.

use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::abi::{self, FRAMES_DONE, board};
use crate::frame_clock::FRAME_MCLK;
use crate::host::{self, FrameLog};
use crate::window;

const MOST_SAMPLES_IN_A_FRAME: usize = 1024;
pub const EXIT_QUIT: i32 = 0;

struct Run {
    log: Option<FrameLog>,
    frame_limit: Option<u32>,
}

static RUN: Mutex<Run> = Mutex::new(Run {
    log: None,
    frame_limit: None,
});

fn run() -> MutexGuard<'static, Run> {
    RUN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The run ends after `frame_limit` frames; 0 is no limit.
pub fn begin(log: Option<FrameLog>, frame_limit: u32) {
    *run() = Run {
        log,
        frame_limit: Some(frame_limit).filter(|limit| *limit > 0),
    };
}

pub fn finish_frame() {
    let frame = FRAMES_DONE.load(Ordering::Relaxed);
    let mut samples = [[0; 2]; MOST_SAMPLES_IN_A_FRAME];
    let count = board().end_frame((i64::from(frame) + 1) * FRAME_MCLK, &mut samples);
    host::record_sound(&samples[..count]);
    window::play(&samples[..count]);
    abi::with_vdp(|vdp| {
        if let Some(log) = &mut run().log {
            vdp.picture.blank_margins();
            abi::with_ram(|ram| log.record(frame, &vdp.picture, ram));
        }
        window::present(&vdp.picture);
    });
    host::before_wait(frame);
    window::wait_for_next_frame();
    host::after_wait(frame + 1);
    if let Some((status, reason)) = end_of_run(frame + 1) {
        finish_log();
        window::close();
        host::exit(status, &reason)
    }
}

fn end_of_run(frames: u32) -> Option<(i32, String)> {
    let limit = run().frame_limit;
    if let Some(limit) = limit.filter(|limit| frames >= *limit) {
        return Some((EXIT_QUIT, format!("reached --frames {limit}")));
    }
    if let Some(reason) = window::quit_reason() {
        return Some((EXIT_QUIT, reason));
    }
    host::quit_signal(frames)
}

pub fn finish_log() {
    if let Some(log) = run().log.take() {
        log.finish();
    }
}
