//! What the C that is not ported yet calls. Each function goes when its last C caller does.

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::psg::Psg;

static PSG: Mutex<Psg> = Mutex::new(Psg::new());

fn psg() -> MutexGuard<'static, Psg> {
    PSG.lock().unwrap_or_else(PoisonError::into_inner)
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
