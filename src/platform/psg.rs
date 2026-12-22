//! The SN76489 sound chip: three square waves and a noise channel.

use std::collections::VecDeque;

pub const SAMPLE_MCLK: u64 = 240;
/// A caller that drains once per frame, 3734 samples, never fills the queue.
const QUEUED_SAMPLES: usize = 8192;

/// Full volume is a +-2040 square in the same units as one FM channel's +-8191, and each attenuation step is
/// 2 dB. The mixer adds the two chips with equal gain, so this table also sets their ratio.
const VOLUME: [i16; 16] = [
    2040, 1620, 1287, 1022, 812, 645, 512, 407, 323, 257, 204, 162, 129, 102, 81, 0,
];
const SILENT: u8 = 15;
const RATE_OF_TONE_3: u8 = 3;
const SHIFT_START: u16 = 0x8000;

#[derive(Clone, Copy)]
struct Tone {
    period: u16,
    counter: u16,
    attenuation: u8,
    high: bool,
}

impl Tone {
    const RESET: Self = Self {
        period: 0,
        counter: 0,
        attenuation: SILENT,
        high: false,
    };

    /// Returns whether the wave went from low to high.
    fn tick(&mut self) -> bool {
        let reload = self.period.max(1);
        if self.counter == 0 {
            self.counter = reload;
        }
        self.counter -= 1;
        if self.counter > 0 {
            return false;
        }
        self.high = !self.high;
        self.counter = reload;
        self.high
    }
}

struct Noise {
    shift: u16,
    counter: u16,
    rate: u8,
    white: bool,
    high: bool,
    attenuation: u8,
}

impl Noise {
    const RESET: Self = Self {
        shift: SHIFT_START,
        counter: 0,
        rate: 0,
        white: false,
        high: false,
        attenuation: SILENT,
    };

    fn control(&mut self, value: u8) {
        *self = Self {
            rate: value & 3,
            white: value & 4 != 0,
            attenuation: self.attenuation,
            ..Self::RESET
        };
    }

    fn step(&mut self) {
        let tap = if self.white { self.shift >> 3 } else { 0 };
        let feedback = (self.shift ^ tap) & 1;
        self.shift = self.shift >> 1 | feedback << 15;
    }

    fn tick(&mut self, tone_3_rose: bool) {
        if self.rate == RATE_OF_TONE_3 {
            if tone_3_rose {
                self.step();
            }
            return;
        }
        let period = 16 << self.rate;
        if self.counter == 0 {
            self.counter = period;
        }
        self.counter -= 1;
        if self.counter == 0 {
            self.high = !self.high;
            self.counter = period;
            if self.high {
                self.step();
            }
        }
    }
}

/// Writes take effect in call order at the first sample at or after their time that is not yet made.
/// A write first makes every sample before it; those wait in a queue for `run_until`.
pub struct Psg {
    tones: [Tone; 3],
    noise: Noise,
    latch: u8,
    next_sample: u64,
    queue: VecDeque<i16>,
}

impl Psg {
    pub const fn new() -> Self {
        Self {
            tones: [Tone::RESET; 3],
            noise: Noise::RESET,
            latch: 3,
            next_sample: 0,
            queue: VecDeque::new(),
        }
    }

    fn sample(&mut self) -> i16 {
        let signed = |attenuation: u8, high: bool| {
            let gain = VOLUME[usize::from(attenuation)];
            if high { gain } else { -gain }
        };
        let tones = self.tones.map(|tone| signed(tone.attenuation, tone.high));
        let noise = signed(self.noise.attenuation, self.noise.shift & 1 != 0);
        let sum = tones.iter().sum::<i16>() + noise;

        let [_, _, tone_3_rose] = self.tones.each_mut().map(Tone::tick);
        self.noise.tick(tone_3_rose);
        self.next_sample += SAMPLE_MCLK;
        sum
    }

    pub fn write(&mut self, value: u8, time: u64) {
        while self.next_sample < time {
            if self.queue.len() == QUEUED_SAMPLES {
                self.queue.pop_front();
            }
            let sample = self.sample();
            self.queue.push_back(sample);
        }
        let first_byte = value & 0x80 != 0;
        if first_byte {
            self.latch = value >> 4 & 7;
        }
        let sets_attenuation = self.latch & 1 != 0;
        let tone = self.tones.get_mut(usize::from(self.latch >> 1));
        match (tone, sets_attenuation) {
            (Some(tone), true) => tone.attenuation = value & 15,
            (None, true) => self.noise.attenuation = value & 15,
            (Some(tone), false) if first_byte => {
                tone.period = tone.period & 0x3F0 | u16::from(value & 15);
            }
            (Some(tone), false) => {
                tone.period = tone.period & 0x00F | u16::from(value & 0x3F) << 4;
            }
            (None, false) => self.noise.control(value),
        }
    }

    fn queued_until(&self, time: u64) -> usize {
        let first = self.next_sample - self.queue.len() as u64 * SAMPLE_MCLK;
        let samples = time.saturating_sub(first).div_ceil(SAMPLE_MCLK) as usize;
        samples.min(self.queue.len())
    }

    pub fn samples_until(&self, time: u64) -> usize {
        let unmade = time.saturating_sub(self.next_sample).div_ceil(SAMPLE_MCLK);
        self.queued_until(time) + unmade as usize
    }

    /// Fills `out`, which holds at most `samples_until(time)` samples.
    pub fn run_until(&mut self, time: u64, out: &mut [i16]) {
        let queued = self.queued_until(time).min(out.len());
        let (from_queue, unmade) = out.split_at_mut(queued);
        for (slot, sample) in from_queue.iter_mut().zip(self.queue.drain(..queued)) {
            *slot = sample;
        }
        for slot in unmade {
            *slot = self.sample();
        }
    }
}
