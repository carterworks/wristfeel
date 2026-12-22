//! The YM2612 sound chip: six channels of four FM operators, the last of which can play samples instead.

use std::array;
use std::collections::VecDeque;
use std::f64::consts::PI;
use std::sync::LazyLock;

const SAMPLE_MCLK: u64 = 1008;
/// A caller that drains once per frame, 889 samples, never fills the queue.
const QUEUED_SAMPLES: usize = 8192;
const SAMPLED_CHANNEL: usize = 5;
/// The channel whose operators can each have their own pitch.
const SPLIT_CHANNEL: usize = 2;
const SILENT: i32 = 1023;
const QUIETEST: usize = 3328;
/// Where a repeating envelope turns around.
const SSG_END: i32 = 0x200;

const KEY_CODE: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 3, 3, 3, 3, 3, 3];

/// Measured on the chip: detune in frequency-number units, by the low bits of the setting and the key code.
const DETUNE: [[u8; 32]; 4] = [
    [0; 32],
    [
        0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 8, 8,
        8, 8,
    ],
    [
        1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 8, 8, 9, 10, 11, 12, 13, 14,
        16, 16, 16, 16,
    ],
    [
        2, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 8, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19,
        20, 22, 22, 22, 22,
    ],
];

const SLOW_RATES: [[i32; 8]; 4] = [
    [0, 1, 0, 1, 0, 1, 0, 1],
    [0, 1, 0, 1, 1, 1, 0, 1],
    [0, 1, 1, 1, 0, 1, 1, 1],
    [0, 1, 1, 1, 1, 1, 1, 1],
];
const FAST_RATES: [[i32; 8]; 4] = [
    [1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 2, 1, 1, 1, 2],
    [1, 2, 1, 2, 1, 2, 1, 2],
    [1, 2, 2, 2, 1, 2, 2, 2],
];

const LFO_PERIOD: [u8; 8] = [108, 77, 71, 67, 62, 44, 8, 5];
const TREMOLO_SHIFT: [u8; 4] = [8, 3, 1, 0];
/// Registers list the operators in this order.
const OPERATOR_OF_REGISTER: [usize; 4] = [0, 2, 1, 3];

/// By vibrato depth and quarter-wave step: each of the top seven bits of the frequency number contributes its
/// weight shifted right by both amounts, scaled and truncated bit by bit. A shift of 7 contributes nothing.
const VIBRATO_SHIFTS: [[[u8; 8]; 2]; 8] = [
    [[7, 7, 7, 7, 7, 7, 7, 7], [7, 7, 7, 7, 7, 7, 7, 7]],
    [[7, 7, 7, 7, 7, 7, 7, 7], [7, 7, 7, 7, 2, 2, 2, 2]],
    [[7, 7, 7, 7, 7, 7, 1, 1], [7, 7, 7, 2, 2, 2, 7, 7]],
    [[7, 7, 7, 7, 1, 1, 1, 1], [7, 7, 2, 2, 7, 7, 2, 2]],
    [[7, 7, 7, 1, 1, 1, 1, 0], [7, 7, 2, 7, 7, 7, 2, 7]],
    [[7, 7, 1, 1, 0, 0, 0, 0], [7, 7, 7, 2, 7, 7, 2, 1]],
    [[7, 7, 1, 1, 0, 0, 0, 0], [7, 7, 7, 2, 7, 7, 2, 1]],
    [[7, 7, 1, 1, 0, 0, 0, 0], [7, 7, 7, 2, 7, 7, 2, 1]],
];

struct Tables {
    /// The sine wave as attenuation, 256 steps to a halving.
    log_sine: [i32; 1024],
    /// Attenuation back to a level.
    level: [i32; QUIETEST],
    vibrato: [[[i32; 8]; 128]; 8],
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let log_sine = |step: usize| {
        let sine = ((2.0 * step as f64 + 1.0) * PI / 1024.0).sin();
        ((-sine.abs().log2() * 256.0).max(0.0) + 0.5).floor() as i32
    };
    // A 12-bit mantissa rounded from 16 bits, then shifted per octave: the plain curve differs by up to 2.
    let mantissa = |step: usize| {
        let exact = (65536.0 / 2f64.powf((step + 1) as f64 / 256.0)).floor() as i32 >> 4;
        ((exact >> 1) + (exact & 1)) << 2
    };
    let vibrato = |depth: usize, frequency: i32, step: usize| {
        let [a, b] = VIBRATO_SHIFTS[depth].map(|shifts| shifts[step]);
        let bits = (0..7).map(|bit| frequency & 1 << bit);
        bits.map(|bit| ((bit >> a) + (bit >> b)) << depth.saturating_sub(5) >> 2)
            .sum()
    };
    Tables {
        log_sine: array::from_fn(log_sine),
        level: array::from_fn(|step| mantissa(step & 255) >> (step >> 8)),
        vibrato: array::from_fn(|depth| {
            array::from_fn(|frequency| {
                array::from_fn(|step| vibrato(depth, frequency as i32, step))
            })
        }),
    }
});

#[derive(Clone, Copy)]
struct Pitch {
    frequency: u16,
    block: u8,
}

impl Pitch {
    const RESET: Self = Self {
        frequency: 0,
        block: 0,
    };

    fn key_code(self) -> u8 {
        self.block << 2 | KEY_CODE[usize::from(self.frequency >> 7 & 15)]
    }
}

struct Lfo {
    enabled: bool,
    rate: u8,
    counter: u8,
    step: u8,
}

impl Lfo {
    const RESET: Self = Self {
        enabled: false,
        rate: 0,
        counter: 0,
        step: 0,
    };

    fn control(&mut self, value: u8) {
        let rate = value & 7;
        if value & 8 == 0 {
            *self = Self {
                rate,
                ..Self::RESET
            };
            return;
        }
        if !self.enabled || rate != self.rate {
            self.counter = LFO_PERIOD[usize::from(rate)];
        }
        self.enabled = true;
        self.rate = rate;
    }

    fn tick(&mut self) {
        if !self.enabled {
            return;
        }
        self.counter -= 1;
        if self.counter == 0 {
            self.counter = LFO_PERIOD[usize::from(self.rate)];
            self.step = (self.step + 1) & 127;
        }
    }

    fn tremolo(&self) -> i32 {
        let distance = if self.step < 64 {
            self.step ^ 63
        } else {
            self.step & 63
        };
        i32::from(distance) * 2
    }

    /// 32 steps per cycle: the second quarter mirrors the first, and the second half negates the first.
    fn vibrato(&self, frequency: u16, depth: u8, tables: &Tables) -> i32 {
        if !self.enabled || depth == 0 {
            return 0;
        }
        let step = self.step >> 2;
        let quarter = if step & 8 != 0 { !step & 7 } else { step & 7 };
        let offset =
            tables.vibrato[usize::from(depth)][usize::from(frequency >> 4)][usize::from(quarter)];
        if step & 16 != 0 { -offset } else { offset }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Envelope {
    Off,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy)]
struct Operator {
    phase: u32,
    attenuation: i32,
    envelope: Envelope,
    keyed: bool,
    total_level: u8,
    multiple: u8,
    detune: u8,
    key_scale: u8,
    attack: u8,
    decay: u8,
    sustain: u8,
    release: u8,
    sustain_level: u8,
    tremolo: bool,
    ssg: u8,
    ssg_flipped: bool,
}

impl Operator {
    const RESET: Self = Self {
        phase: 0,
        attenuation: SILENT,
        envelope: Envelope::Off,
        keyed: false,
        total_level: 0,
        multiple: 0,
        detune: 0,
        key_scale: 0,
        attack: 0,
        decay: 0,
        sustain: 0,
        release: 0,
        sustain_level: 0,
        tremolo: false,
        ssg: 0,
        ssg_flipped: false,
    };

    fn set(&mut self, register: u8, value: u8) {
        match register & 0xF0 {
            0x30 => {
                self.detune = value >> 4 & 7;
                self.multiple = value & 15;
            }
            0x40 => self.total_level = value & 0x7F,
            0x50 => {
                self.key_scale = value >> 6;
                self.attack = value & 0x1F;
            }
            0x60 => {
                self.tremolo = value & 0x80 != 0;
                self.decay = value & 0x1F;
            }
            0x70 => self.sustain = value & 0x1F,
            0x80 => {
                self.sustain_level = value >> 4;
                self.release = value & 15;
            }
            _ => self.ssg = value & 15,
        }
    }

    fn is_released(&self) -> bool {
        matches!(self.envelope, Envelope::Release | Envelope::Off)
    }

    fn repeats(&self) -> bool {
        self.ssg & 8 != 0
    }

    fn is_inverted(&self) -> bool {
        self.repeats() && !self.is_released() && (self.ssg & 4 != 0) != self.ssg_flipped
    }

    /// The offset wraps within 12 bits without touching the block, and detune keeps the plain key code.
    fn increment(&self, pitch: Pitch, vibrato: i32) -> u32 {
        let frequency = (u32::from(pitch.frequency) << 1).wrapping_add_signed(vibrato) & 0xFFF;
        let plain = frequency << pitch.block >> 2;
        let detune = DETUNE[usize::from(self.detune & 3)][usize::from(pitch.key_code())];
        let detuned = if self.detune & 4 == 0 {
            plain + u32::from(detune)
        } else {
            plain.wrapping_sub(u32::from(detune))
        } & 0x1FFFF;
        if self.multiple == 0 {
            detuned >> 1
        } else {
            detuned * u32::from(self.multiple)
        }
    }

    fn output(&self, modulation: i32, tremolo: i32, tables: &Tables) -> i32 {
        if self.envelope == Envelope::Off {
            return 0;
        }
        let step = ((self.phase >> 10).wrapping_add_signed(modulation) & 0x3FF) as usize;
        let mut attenuation = self.attenuation;
        if self.is_inverted() {
            attenuation = (SSG_END - attenuation) & 0x3FF;
        }
        attenuation += i32::from(self.total_level) * 8;
        if self.tremolo {
            attenuation += tremolo;
        }
        let level = tables
            .level
            .get((4 * attenuation + tables.log_sine[step]) as usize)
            .copied()
            .unwrap_or(0);
        if step & 0x200 != 0 { -level } else { level }
    }

    fn start(&mut self, key_code: u8) {
        let rate = 2 * self.attack + (key_code >> (3 - self.key_scale));
        if rate >= 62 {
            self.attenuation = 0;
        }
        if self.attenuation == 0 {
            self.end_attack();
        } else {
            self.envelope = Envelope::Attack;
        }
    }

    fn end_attack(&mut self) {
        self.attenuation = 0;
        self.envelope = if self.sustain_level == 0 {
            Envelope::Sustain
        } else {
            Envelope::Decay
        };
    }

    fn key(&mut self, on: bool, key_code: u8) {
        if on == self.keyed {
            return;
        }
        self.keyed = on;
        if on {
            self.phase = 0;
            self.ssg_flipped = false;
            self.start(key_code);
        } else if !self.is_released() {
            if self.is_inverted() {
                self.attenuation = (SSG_END - self.attenuation) & 0x3FF;
            }
            self.envelope = Envelope::Release;
        }
    }

    fn repeat(&mut self, key_code: u8) {
        if !self.repeats() || self.attenuation < SSG_END || self.is_released() {
            return;
        }
        let holds = self.ssg & 1 != 0;
        let alternates = self.ssg & 2 != 0;
        let attacking = self.envelope == Envelope::Attack;
        if holds {
            self.ssg_flipped |= alternates;
            if !attacking && !self.is_inverted() {
                self.attenuation = SILENT;
            }
            return;
        }
        if alternates {
            self.ssg_flipped = !self.ssg_flipped;
        } else {
            self.phase = 0;
        }
        if !attacking {
            self.start(key_code);
        }
    }

    fn envelope_rate(&self, key_code: u8) -> u8 {
        let rate = match self.envelope {
            Envelope::Off => 0,
            Envelope::Attack => 2 * self.attack,
            Envelope::Decay => 2 * self.decay,
            Envelope::Sustain => 2 * self.sustain,
            Envelope::Release => 4 * self.release + 2,
        };
        if rate == 0 {
            return 0;
        }
        (rate + (key_code >> (3 - self.key_scale))).min(63)
    }

    fn update_envelope(&mut self, key_code: u8, counter: u16) {
        let rate = self.envelope_rate(key_code);
        if self.envelope == Envelope::Off || rate == 0 {
            return;
        }
        let Some(mut step) = envelope_step(rate, counter) else {
            return;
        };
        if self.repeats() && self.envelope != Envelope::Attack {
            if self.attenuation >= SSG_END {
                return;
            }
            step *= 4;
        }
        if self.envelope == Envelope::Attack {
            self.attenuation += (!self.attenuation * step) >> 4;
            if self.attenuation <= 0 {
                self.end_attack();
            }
            return;
        }
        self.attenuation += step;
        match self.envelope {
            Envelope::Decay => {
                let level = i32::from(self.sustain_level);
                if self.attenuation >= if level == 15 { 992 } else { 32 * level } {
                    self.envelope = Envelope::Sustain;
                }
            }
            Envelope::Sustain => self.attenuation = self.attenuation.min(SILENT),
            Envelope::Release | Envelope::Attack | Envelope::Off => {
                if self.attenuation >= if self.repeats() { SSG_END } else { SILENT } {
                    self.attenuation = SILENT;
                    self.envelope = Envelope::Off;
                }
            }
        }
    }
}

/// How far an envelope moves at this count, or None between its steps.
fn envelope_step(rate: u8, counter: u16) -> Option<i32> {
    let pattern = usize::from(rate & 3);
    let fast = |scale: u8| Some(FAST_RATES[pattern][usize::from(counter & 7)] << scale);
    match rate {
        0..48 => {
            let shift = 11 - (rate >> 2);
            let due = counter.trailing_zeros() >= u32::from(shift);
            due.then(|| SLOW_RATES[pattern][usize::from(counter >> shift & 7)])
        }
        48..60 => fast((rate - 48) >> 2),
        _ => Some(8),
    }
}

#[derive(Clone, Copy)]
struct Channel {
    operators: [Operator; 4],
    pitch: Pitch,
    feedback: u8,
    algorithm: u8,
    pan: u8,
    tremolo: u8,
    vibrato: u8,
    last_2: i32,
    last_1_and_2: i32,
    last_1: [i32; 2],
}

impl Channel {
    const RESET: Self = Self {
        operators: [Operator::RESET; 4],
        pitch: Pitch::RESET,
        feedback: 0,
        algorithm: 0,
        pan: 0xC0,
        tremolo: 0,
        vibrato: 0,
        last_2: 0,
        last_1_and_2: 0,
        last_1: [0; 2],
    };

    fn sample(&mut self, pitches: &[Pitch; 4], lfo: &Lfo, tables: &Tables) -> i32 {
        let tremolo = lfo.tremolo() >> TREMOLO_SHIFT[usize::from(self.tremolo)];
        let [op1, op2, op3, op4] = self
            .operators
            .each_ref()
            .map(|operator| move |input: i32| operator.output(input >> 1, tremolo, tables));
        let feedback = match self.feedback {
            0 => 0,
            shift => (self.last_1[0] + self.last_1[1]) >> (9 - shift),
        };
        let out1 = op1(feedback);
        let (out2, sum) = match self.algorithm {
            0 => (op2(out1), op4(op3(self.last_2))),
            1 => (op2(0), op4(op3(self.last_1_and_2))),
            2 => (op2(0), op4(op3(self.last_2) + out1)),
            3 => (op2(out1), op4(self.last_2 + op3(0))),
            4 => {
                let out2 = op2(out1);
                (out2, out2 + op4(op3(0)))
            }
            5 => {
                let out2 = op2(out1);
                (out2, out2 + op3(self.last_1[0]) + op4(out1))
            }
            6 => {
                let out2 = op2(out1);
                (out2, out2 + op3(0) + op4(0))
            }
            _ => {
                let out2 = op2(0);
                (out2, out1 + out2 + op3(0) + op4(0))
            }
        };
        self.last_2 = out2;
        self.last_1_and_2 = out1 + out2;
        self.last_1 = [out1, self.last_1[0]];
        for (operator, pitch) in self.operators.iter_mut().zip(pitches) {
            let vibrato = lfo.vibrato(pitch.frequency, self.vibrato, tables);
            operator.phase = operator
                .phase
                .wrapping_add(operator.increment(*pitch, vibrato));
        }
        sum.clamp(-8192, 8191)
    }
}

struct Timers {
    mode: u8,
    expired: u8,
    period_a: u16,
    period_b: u8,
    counter_a: u16,
    counter_b: u16,
    next_sample: u64,
    /// Timer A pressed the split channel's keys.
    keyed: bool,
}

impl Timers {
    const RESET: Self = Self {
        mode: 0,
        expired: 0,
        period_a: 0,
        period_b: 0,
        counter_a: 1024,
        counter_b: 4096,
        next_sample: 0,
        keyed: false,
    };

    fn reload_a(&self) -> u16 {
        1024 - self.period_a
    }

    fn reload_b(&self) -> u16 {
        (256 - u16::from(self.period_b)) * 16
    }

    fn set(&mut self, register: u8, value: u8) {
        match register {
            0x24 => self.period_a = u16::from(value) << 2 | self.period_a & 3,
            0x25 => self.period_a = self.period_a & 0x3FC | u16::from(value & 3),
            0x26 => self.period_b = value,
            _ => {
                let started = value & !self.mode;
                if started & 1 != 0 {
                    self.counter_a = self.reload_a();
                }
                if started & 2 != 0 {
                    self.counter_b = self.reload_b();
                }
                self.mode = value;
                self.expired &= !(value >> 4);
            }
        }
    }

    /// Returns whether timer A presses the split channel's keys.
    fn tick(&mut self) -> bool {
        let mut presses_keys = false;
        if self.mode & 1 != 0 {
            self.counter_a -= 1;
            if self.counter_a == 0 {
                self.counter_a = self.reload_a();
                self.expired |= self.mode >> 2 & 1;
                presses_keys = self.mode & 0xC0 == 0x80;
            }
        }
        if self.mode & 2 != 0 {
            self.counter_b -= 1;
            if self.counter_b == 0 {
                self.counter_b = self.reload_b();
                self.expired |= self.mode >> 2 & 2;
            }
        }
        presses_keys
    }
}

/// Writes take effect in call order at the first sample at or after their time that is not yet made.
/// A write or a status read first makes every sample before it; those wait in a queue for `run_until`.
pub struct Ym2612 {
    channels: [Channel; 6],
    split_pitches: [Pitch; 3],
    split_high: u8,
    address: u8,
    second_part: bool,
    dac: u8,
    dac_enabled: bool,
    lfo: Lfo,
    envelope_phase: u8,
    envelope_counter: u16,
    timers: Timers,
    next_sample: u64,
    queue: VecDeque<[i16; 2]>,
}

impl Ym2612 {
    pub const fn new() -> Self {
        Self {
            channels: [Channel::RESET; 6],
            split_pitches: [Pitch::RESET; 3],
            split_high: 0,
            address: 0,
            second_part: false,
            dac: 128,
            dac_enabled: false,
            lfo: Lfo::RESET,
            envelope_phase: 0,
            envelope_counter: 0,
            timers: Timers::RESET,
            next_sample: 0,
            queue: VecDeque::new(),
        }
    }

    fn pitches(&self, channel: usize) -> [Pitch; 4] {
        let whole = self.channels[channel].pitch;
        if channel == SPLIT_CHANNEL && self.timers.mode & 0xC0 != 0 {
            let [third, first, second] = self.split_pitches;
            return [first, second, third, whole];
        }
        [whole; 4]
    }

    fn key(&mut self, channel: usize, pressed: [bool; 4]) {
        let pitches = self.pitches(channel);
        let operators = self.channels[channel].operators.iter_mut();
        for ((operator, pitch), on) in operators.zip(pitches).zip(pressed) {
            operator.key(on, pitch.key_code());
        }
    }

    fn run_timers(&mut self, sample: u64) {
        while self.timers.next_sample < sample {
            if self.timers.keyed {
                self.key(SPLIT_CHANNEL, [false; 4]);
            }
            self.timers.keyed = self.timers.tick();
            if self.timers.keyed {
                self.key(SPLIT_CHANNEL, [true; 4]);
            }
            self.timers.next_sample += 1;
        }
    }

    fn for_each_operator(&mut self, change: impl Fn(&mut Operator, u8)) {
        for channel in 0..self.channels.len() {
            if channel == SAMPLED_CHANNEL && self.dac_enabled {
                continue;
            }
            let pitches = self.pitches(channel);
            let operators = self.channels[channel].operators.iter_mut();
            for (operator, pitch) in operators.zip(pitches) {
                change(operator, pitch.key_code());
            }
        }
    }

    fn sample(&mut self, tables: &Tables) -> [i16; 2] {
        self.for_each_operator(Operator::repeat);
        let mut sides = [0; 2];
        for channel in 0..self.channels.len() {
            let level = if channel == SAMPLED_CHANNEL && self.dac_enabled {
                (i32::from(self.dac) - 128) * 64
            } else {
                let pitches = self.pitches(channel);
                self.channels[channel].sample(&pitches, &self.lfo, tables)
            };
            for (side, bit) in sides.iter_mut().zip([0x80, 0x40]) {
                if self.channels[channel].pan & bit != 0 {
                    *side += level;
                }
            }
        }
        self.lfo.tick();
        self.envelope_phase += 1;
        if self.envelope_phase == 3 {
            self.envelope_phase = 0;
            self.envelope_counter = self.envelope_counter % 4095 + 1;
            let counter = self.envelope_counter;
            self.for_each_operator(|operator, key_code| {
                operator.update_envelope(key_code, counter);
            });
        }
        self.next_sample += 1;
        self.run_timers(self.next_sample);
        sides.map(|side: i32| side.clamp(i16::MIN.into(), i16::MAX.into()) as i16)
    }

    fn queue_until(&mut self, sample: u64) {
        while self.next_sample < sample {
            if self.queue.len() == QUEUED_SAMPLES {
                self.queue.pop_front();
            }
            let sample = self.sample(&TABLES);
            self.queue.push_back(sample);
        }
    }

    /// One address latch serves both data ports, and the address port that set it picks the part.
    pub fn write(&mut self, port: u8, value: u8, time: u64) {
        self.queue_until(time.div_ceil(SAMPLE_MCLK));
        if port & 1 == 0 {
            self.address = value;
            self.second_part = port & 2 != 0;
            return;
        }
        let first_channel = if self.second_part { 3 } else { 0 };
        let channel = first_channel + usize::from(self.address & 3);
        match self.address {
            0..0x30 if self.second_part => {}
            0x22 => self.lfo.control(value),
            0x24..=0x27 => {
                self.run_timers(self.next_sample);
                self.timers.set(self.address, value);
            }
            0x28 if value & 3 != 3 => {
                let channel = usize::from(value & 3) + if value & 4 != 0 { 3 } else { 0 };
                self.key(
                    channel,
                    [0x10, 0x20, 0x40, 0x80].map(|bit| value & bit != 0),
                );
            }
            0x2A => self.dac = value,
            0x2B => self.dac_enabled = value & 0x80 != 0,
            0xA8..=0xAA if !self.second_part => {
                self.split_pitches[usize::from(self.address - 0xA8)] = Pitch {
                    frequency: u16::from(self.split_high & 7) << 8 | u16::from(value),
                    block: self.split_high >> 3,
                };
            }
            0xAB..=0xAE if !self.second_part => self.split_high = value & 0x3F,
            0x30.. if self.address & 3 != 3 => self.write_channel(channel, value),
            _ => {}
        }
    }

    fn write_channel(&mut self, channel: usize, value: u8) {
        let channel = &mut self.channels[channel];
        match self.address {
            0x30..0xA0 => {
                let operator = OPERATOR_OF_REGISTER[usize::from(self.address >> 2 & 3)];
                channel.operators[operator].set(self.address, value);
            }
            0xA0..0xA4 => {
                channel.pitch.frequency = channel.pitch.frequency & 0x700 | u16::from(value);
            }
            0xA4..0xA8 => {
                channel.pitch.frequency =
                    channel.pitch.frequency & 0xFF | u16::from(value & 7) << 8;
                channel.pitch.block = value >> 3 & 7;
            }
            0xB0..0xB4 => {
                channel.feedback = value >> 3 & 7;
                channel.algorithm = value & 7;
            }
            0xB4..0xB8 => {
                channel.pan = value & 0xC0;
                channel.tremolo = value >> 4 & 3;
                channel.vibrato = value & 7;
            }
            _ => {}
        }
    }

    /// Bit 0 for timer A and bit 1 for timer B.
    pub fn expired_timers(&mut self, time: u64) -> u8 {
        let sample = time.div_ceil(SAMPLE_MCLK);
        self.queue_until(sample);
        self.run_timers(sample);
        self.timers.expired
    }

    /// Returns how much of `out` it filled.
    pub fn run_until(&mut self, time: u64, out: &mut [[i16; 2]]) -> usize {
        let target = time.div_ceil(SAMPLE_MCLK);
        let first = self.next_sample - self.queue.len() as u64;
        let count = out.len().min(target.saturating_sub(first) as usize);
        for slot in &mut out[..count] {
            *slot = match self.queue.pop_front() {
                Some(sample) => sample,
                None => self.sample(&TABLES),
            };
        }
        count
    }
}
