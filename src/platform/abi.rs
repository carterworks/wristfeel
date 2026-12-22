//! What the C that is not ported yet calls. Each function goes when its last C caller does.

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::psg::Psg;
use crate::ym2612::Ym2612;

static PSG: Mutex<Psg> = Mutex::new(Psg::new());
static YM2612: Mutex<Ym2612> = Mutex::new(Ym2612::new());

fn psg() -> MutexGuard<'static, Psg> {
    PSG.lock().unwrap_or_else(PoisonError::into_inner)
}

fn ym2612() -> MutexGuard<'static, Ym2612> {
    YM2612.lock().unwrap_or_else(PoisonError::into_inner)
}

#[unsafe(no_mangle)]
extern "C" fn psg_reset() {
    *psg() = Psg::new();
}

#[unsafe(no_mangle)]
extern "C" fn psg_write(value: u8, time: u64) {
    psg().write(value, time);
}

#[unsafe(no_mangle)]
extern "C" fn psg_samples_until(time: u64) -> usize {
    psg().samples_until(time)
}

/// # Safety
/// `out` must hold `count` samples.
#[unsafe(no_mangle)]
unsafe extern "C" fn psg_run_until(time: u64, out: *mut i16, count: usize) {
    // SAFETY: the caller passes an array of `count` samples.
    let out = unsafe { std::slice::from_raw_parts_mut(out, count) };
    psg().run_until(time, out);
}

#[unsafe(no_mangle)]
extern "C" fn ym2612_reset() {
    *ym2612() = Ym2612::new();
}

#[unsafe(no_mangle)]
extern "C" fn ym2612_write(port: u8, value: u8, time: u64) {
    ym2612().write(port, value, time);
}

#[unsafe(no_mangle)]
extern "C" fn ym2612_expired_timers(time: u64) -> u8 {
    ym2612().expired_timers(time)
}

/// # Safety
/// `out` must hold `frames` pairs of samples.
#[unsafe(no_mangle)]
unsafe extern "C" fn ym2612_run_until(time: u64, out: *mut [i16; 2], frames: usize) -> usize {
    // SAFETY: the caller passes an array of `frames` pairs.
    let out = unsafe { std::slice::from_raw_parts_mut(out, frames) };
    ym2612().run_until(time, out)
}
