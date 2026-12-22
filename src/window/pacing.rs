//! How long a frame lasts, and how much sound waits in the queue of the sound device.

use ristar_platform::frame_clock::FRAME_MCLK;

const MASTER_CLOCK: f64 = 53_693_175.0;
pub const SAMPLE_RATE: u32 = 48000;
pub const DEVICE_BUFFER_FRAMES: u32 = 1024;
pub const TARGET_FRAMES: u32 = 3 * DEVICE_BUFFER_FRAMES;
const MOST_QUEUED_FRAMES: u32 = SAMPLE_RATE / 4;
const MOST_CORRECTION: f64 = 0.02;

/// The silence to queue before the next `frames` of sound, or nothing when the queue is too full for them.
///
/// An empty queue means that the device ran dry or has just opened: filling the cushion at once avoids
/// crackling until the pacing catches up.
pub const fn silence_before(queued: u32, frames: u32) -> Option<u32> {
    match queued {
        0 => Some(TARGET_FRAMES.saturating_sub(frames)),
        1..=MOST_QUEUED_FRAMES => Some(0),
        _ => None,
    }
}

/// The sound device's clock is the real one: a frame lasts as long as its sound plays, so its time follows
/// the level of the queue. The device drains whole buffers, hence the smoothing. The limit bounds how far a
/// wrong device clock can change the game's speed (SDL's dummy driver runs about 1% fast).
pub struct Pace {
    ticks_per_second: u64,
    frame_ticks: f64,
    queue_level: f64,
    next: u64,
}

impl Pace {
    pub fn starting(now: u64, ticks_per_second: u64) -> Self {
        Self {
            ticks_per_second,
            frame_ticks: ticks_per_second as f64 * FRAME_MCLK as f64 / MASTER_CLOCK,
            queue_level: f64::from(TARGET_FRAMES),
            next: now,
        }
    }

    fn frame_length(&mut self, queued: Option<u32>) -> u64 {
        let Some(queued) = queued else {
            return self.frame_ticks as u64;
        };
        self.queue_level += (f64::from(queued) - self.queue_level) / 16.0;
        let correction =
            (self.queue_level - f64::from(TARGET_FRAMES)) / (f64::from(SAMPLE_RATE) / 2.0);
        let correction = correction.clamp(-MOST_CORRECTION, MOST_CORRECTION);
        (self.frame_ticks * (1.0 + correction)) as u64
    }

    /// `queued` is the level of the sound queue, if there is sound.
    pub fn end_frame(&mut self, now: u64, queued: Option<u32>) {
        if now > self.next + self.ticks_per_second / 10 {
            self.next = now;
        }
        self.next += self.frame_length(queued);
    }

    pub fn milliseconds_left(&self, now: u64) -> Option<u32> {
        let left = self.next.checked_sub(now).filter(|left| *left > 0)?;
        Some((left * 1000 / self.ticks_per_second).max(1) as u32)
    }
}
