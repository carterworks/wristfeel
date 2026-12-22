//! Turns what the two sound chips make, each at its own rate, into 48 kHz stereo.

use std::array;
use std::f64::consts::PI;

const MASTER_CLOCK: u64 = 53_693_175;
pub const OUTPUT_RATE: u64 = 48_000;
const CUTOFF: u64 = 22_000;
const PHASES: usize = 256;
const Q24: i64 = 1 << 24;
const PI_Q24: i64 = 52_707_179;
const UNITY: i64 = 1 << 30;

struct Sine([i32; 257]);

impl Sine {
    fn new() -> Self {
        Self(array::from_fn(|step| {
            ((step as f64 * PI / 512.0).sin() * 32767.0).round() as i32
        }))
    }

    fn quarter(&self, phase: u32) -> i32 {
        let step = (phase >> 22) as usize;
        let Some(next) = self.0.get(step + 1) else {
            return self.0[step];
        };
        let fraction = i64::from(phase >> 14 & 0xFF);
        self.0[step] + ((i64::from(next - self.0[step]) * fraction) >> 8) as i32
    }

    /// The whole range of `phase` is one turn, and the result has 15 bits of fraction.
    fn at(&self, phase: u32) -> i64 {
        let quarter = phase & 0x3FFF_FFFF;
        let level = match phase >> 30 & 1 {
            0 => self.quarter(quarter),
            _ => self.quarter((1 << 30) - quarter),
        };
        i64::from(if phase >> 31 == 0 { level } else { -level })
    }

    /// `half_turns` and the result have 24 bits of fraction.
    fn sinc(&self, half_turns: i64) -> i64 {
        let angle = (PI_Q24 * half_turns) >> 24;
        if angle == 0 {
            return Q24;
        }
        self.at((half_turns << 7) as u32) * 512 * Q24 / angle
    }
}

/// A windowed-sinc low-pass filter: one row of coefficients for each fraction of an input sample.
fn filter<const TAPS: usize>(input_mclk: u64) -> Vec<[i32; TAPS]> {
    let sine = Sine::new();
    let middle = TAPS / 2;
    let cutoff = 2 * (((CUTOFF * input_mclk) << 24) / MASTER_CLOCK) as i64;
    let coefficient = |phase: usize, tap: usize| {
        let samples_away = (TAPS - 1 - tap) as i64 - middle as i64;
        let distance = (((phase as i64) << 8) + (samples_away << 16)).abs();
        if distance >= (middle as i64) << 16 {
            return 0;
        }
        let across = distance / middle as i64;
        let cosine = |turns: i64| sine.at(((turns + (Q24 >> 1)) << 7) as u32);
        let blackman =
            13_763 + 16_384 * cosine(across << 8) / 32_768 + 2_621 * cosine(across << 9) / 32_768;
        let kernel = sine.sinc((cutoff * distance) >> 16) * cutoff / Q24;
        kernel * blackman.max(0) / 32_768 * 64
    };
    let row = |phase| {
        let raw: [i64; TAPS] = array::from_fn(|tap| coefficient(phase, tap));
        let sum: i64 = raw.iter().sum();
        let mut row = raw.map(|value| value * UNITY / sum);
        row[middle] += UNITY - row.iter().sum::<i64>();
        row.map(|value| value as i32)
    };
    (0..=PHASES).map(row).collect()
}

struct Resampler<const TAPS: usize, const SIDES: usize> {
    input_mclk: u64,
    filter: Vec<[i32; TAPS]>,
    /// Starts with silence, so that the first output has a whole window behind it.
    input: Vec<[i16; SIDES]>,
    /// How many samples, that silence included, were dropped from the front of `input`.
    dropped: u64,
}

impl<const TAPS: usize, const SIDES: usize> Resampler<TAPS, SIDES> {
    fn new(input_mclk: u64) -> Self {
        Self {
            input_mclk,
            filter: filter(input_mclk),
            input: vec![[0; SIDES]; TAPS - 1],
            dropped: 0,
        }
    }

    fn reset(&mut self) {
        self.input = vec![[0; SIDES]; TAPS - 1];
        self.dropped = 0;
    }

    fn sample(&self, output: u64) -> [i64; SIDES] {
        let time = output * MASTER_CLOCK * 16 / OUTPUT_RATE;
        let period = self.input_mclk * 16;
        let phase = time % period * PHASES as u64;
        let weight = (phase % period * 1024 / period) as i64;
        let row = (phase / period) as usize;
        let start = (time / period - self.dropped) as usize;
        let window = self.input.get(start..).unwrap_or_default();

        let mut sums = [0; SIDES];
        let coefficients = self.filter[row].iter().zip(&self.filter[row + 1]);
        for (input, (a, b)) in window.iter().zip(coefficients) {
            let coefficient = (i64::from(*a) * (1024 - weight) + i64::from(*b) * weight) / 1024;
            for (sum, side) in sums.iter_mut().zip(input) {
                *sum += i64::from(*side) * coefficient;
            }
        }
        sums.map(|sum| (sum + UNITY / 2) / UNITY)
    }

    fn drop_before(&mut self, output: u64) {
        let first_needed = output * MASTER_CLOCK * 16 / OUTPUT_RATE / (self.input_mclk * 16);
        let unneeded = ((first_needed - self.dropped) as usize).min(self.input.len());
        self.input.drain(..unneeded);
        self.dropped += unneeded as u64;
    }
}

pub struct Mixer {
    fm: Resampler<87, 2>,
    psg: Resampler<351, 1>,
    elapsed_mclk: u64,
    next_output: u64,
}

impl Mixer {
    pub fn new() -> Self {
        Self {
            fm: Resampler::new(1008),
            psg: Resampler::new(240),
            elapsed_mclk: 0,
            next_output: 0,
        }
    }

    pub fn reset(&mut self) {
        self.fm.reset();
        self.psg.reset();
        self.elapsed_mclk = 0;
        self.next_output = 0;
    }

    pub fn push_fm(&mut self, samples: &[[i16; 2]]) {
        self.fm.input.extend_from_slice(samples);
    }

    pub fn push_psg(&mut self, samples: &[i16]) {
        self.psg.input.extend_from_slice(samples.as_chunks().0);
    }

    /// Fills `out` with the sound of the next `mclk` master clocks, and returns how much of it that took.
    pub fn render(&mut self, mclk: u64, out: &mut [[i16; 2]]) -> usize {
        self.elapsed_mclk += mclk;
        let end = (self.elapsed_mclk * OUTPUT_RATE).div_ceil(MASTER_CLOCK);
        let due = (end - self.next_output) as usize;
        let count = due.min(out.len());
        for slot in &mut out[..count] {
            let [psg] = self.psg.sample(self.next_output);
            let fm = self.fm.sample(self.next_output);
            *slot = fm.map(|side| (side + psg).clamp(i16::MIN.into(), i16::MAX.into()) as i16);
            self.next_output += 1;
        }
        self.fm.drop_before(self.next_output);
        self.psg.drop_before(self.next_output);
        count
    }
}
