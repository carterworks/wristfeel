//! What the C that is not ported yet calls. Each function goes when its last C caller does.

use std::ffi::{CStr, c_char};
use std::slice;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::mixer::Mixer;
use crate::psg::Psg;
use crate::wav::WavWriter;
use crate::ym2612::Ym2612;

static PSG: Mutex<Psg> = Mutex::new(Psg::new());
static YM2612: Mutex<Ym2612> = Mutex::new(Ym2612::new());
static MIXER: LazyLock<Mutex<Mixer>> = LazyLock::new(|| Mutex::new(Mixer::new()));
static WAV: Mutex<Option<WavWriter>> = Mutex::new(None);

fn psg() -> MutexGuard<'static, Psg> {
    PSG.lock().unwrap_or_else(PoisonError::into_inner)
}

fn ym2612() -> MutexGuard<'static, Ym2612> {
    YM2612.lock().unwrap_or_else(PoisonError::into_inner)
}

fn mixer() -> MutexGuard<'static, Mixer> {
    MIXER.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wav() -> MutexGuard<'static, Option<WavWriter>> {
    WAV.lock().unwrap_or_else(PoisonError::into_inner)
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
    let out = unsafe { slice::from_raw_parts_mut(out, count) };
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
    let out = unsafe { slice::from_raw_parts_mut(out, frames) };
    ym2612().run_until(time, out)
}

#[unsafe(no_mangle)]
extern "C" fn mixer_reset() {
    mixer().reset();
}

/// # Safety
/// `samples` must hold `frames` pairs of samples.
#[unsafe(no_mangle)]
unsafe extern "C" fn mixer_push_fm(samples: *const [i16; 2], frames: usize) {
    // SAFETY: the caller passes an array of `frames` pairs.
    mixer().push_fm(unsafe { slice::from_raw_parts(samples, frames) });
}

/// # Safety
/// `samples` must hold `count` samples.
#[unsafe(no_mangle)]
unsafe extern "C" fn mixer_push_psg(samples: *const i16, count: usize) {
    // SAFETY: the caller passes an array of `count` samples.
    mixer().push_psg(unsafe { slice::from_raw_parts(samples, count) });
}

/// # Safety
/// `out` must hold `frames` pairs of samples.
#[unsafe(no_mangle)]
unsafe extern "C" fn mixer_render(mclk: u64, out: *mut [i16; 2], frames: usize) -> usize {
    // SAFETY: the caller passes an array of `frames` pairs.
    mixer().render(mclk, unsafe { slice::from_raw_parts_mut(out, frames) })
}

/// # Safety
/// `path` must be a string.
#[unsafe(no_mangle)]
unsafe extern "C" fn wav_open(path: *const c_char) -> bool {
    // SAFETY: the caller passes a string.
    let path = unsafe { CStr::from_ptr(path) }.to_str().ok();
    *wav() = path.and_then(|path| WavWriter::create(path.as_ref()).ok());
    wav().is_some()
}

/// # Safety
/// `samples` must hold `frames` pairs of samples.
#[unsafe(no_mangle)]
unsafe extern "C" fn wav_write(samples: *const [i16; 2], frames: usize) {
    // SAFETY: the caller passes an array of `frames` pairs.
    let samples = unsafe { slice::from_raw_parts(samples, frames) };
    if let Some(Err(problem)) = wav().as_mut().map(|wav| wav.write(samples)) {
        eprintln!("ristar: the WAV file is incomplete: {problem}");
        *wav() = None;
    }
}

#[unsafe(no_mangle)]
extern "C" fn wav_close() {
    if let Some(Err(problem)) = wav().take().map(WavWriter::finish) {
        eprintln!("ristar: the WAV file is incomplete: {problem}");
    }
}
