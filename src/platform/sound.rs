//! The sound half of the console: the Z80, its memory, the two sound chips and the way out to stereo.

use crate::abi::stop;
use crate::mixer::Mixer;
use crate::psg::Psg;
use crate::wav::WavWriter;
use crate::ym2612::Ym2612;
use crate::z80::{Driver, Z80};

const CYCLE_MCLK: i64 = 15;
/// Measured: the driver's sample loop takes 429, 432 or 435 cycles for 0, 1 or 2 reads of the 68000's memory.
const BANKED_ACCESS_CYCLES: i64 = 3;
/// The FM chip is busy from the next point of a grid that starts with each frame.
const FM_BUSY_GRID_MCLK: i64 = 42;
const FM_BUSY_MCLK: i64 = 1344;
const RAM_BYTES: usize = 0x2000;
const RAM_MASK: u16 = 0x1FFF;
const ROM_END: u32 = 0x40_0000;
/// Sega's start-up code puts this in the Z80's memory to clear the rest of it.
const CLEAR_STUB: std::ops::Range<usize> = 0x2CA..0x2F0;

/// The Z80 comes first, because the translated driver is given the board as a pointer to its Z80.
#[repr(C)]
pub struct SoundBoard {
    z80: Z80,
    rom: &'static [u8],
    ram: [u8; RAM_BYTES],
    bank: u16,
    /// The 68000 asks for the Z80's bus.
    requested: bool,
    /// The 68000 lets the Z80 out of reset.
    released: bool,
    /// The Z80's memory holds the driver.
    driver_loaded: bool,
    /// The Z80 waits for its next reset.
    parked: bool,
    /// The time at which the Z80's cycle count was 0.
    z80_start: i64,
    frame_start: i64,
    fm_busy_until: i64,
    fm: Ym2612,
    psg: Psg,
    mixer: Mixer,
    wav: Option<WavWriter>,
}

impl SoundBoard {
    pub fn new(rom: &'static [u8]) -> Self {
        Self {
            z80: Z80::RESET,
            rom,
            ram: [0; RAM_BYTES],
            bank: 0,
            requested: false,
            released: false,
            driver_loaded: false,
            parked: false,
            z80_start: 0,
            frame_start: 0,
            fm_busy_until: 0,
            fm: Ym2612::new(),
            psg: Psg::new(),
            mixer: Mixer::new(),
            wav: None,
        }
    }

    /// Starts the console again, from time 0. A recording goes on.
    pub fn reset(&mut self) {
        let wav = self.wav.take();
        *self = Self {
            wav,
            ..Self::new(self.rom)
        };
    }

    pub fn record(&mut self, wav: WavWriter) {
        self.wav = Some(wav);
    }

    pub fn stop_recording(&mut self) {
        if let Some(Err(problem)) = self.wav.take().map(WavWriter::finish) {
            eprintln!("ristar: the WAV file is incomplete: {problem}");
        }
    }

    fn trap(&self, problem: &str) -> ! {
        stop(&format!("TRAP z80 pc={:04X}: {problem}\n", self.z80.pc))
    }

    pub fn stop_at_untranslated_address(&self) -> ! {
        self.trap("resume at an untranslated address")
    }

    fn z80_time(&self) -> i64 {
        self.z80_start + self.z80.cycles * CYCLE_MCLK
    }

    fn run_z80_until(&mut self, time: i64) {
        let behind = time - self.z80_time();
        if !self.released || self.requested || !self.driver_loaded || behind <= 0 {
            return;
        }
        self.z80.stop_at = self.z80.cycles + round_up(behind, CYCLE_MCLK);
        while self.z80.cycles < self.z80.stop_at {
            Driver.run(self);
        }
    }

    /// Only the translated driver can run. The game also starts the Z80 with Sega's clear stub, and with empty
    /// memory. Neither does anything the 68000 can see before it loads the driver, so the Z80 waits there.
    fn start_z80(&mut self, time: i64) {
        let resume = round_up(time, CYCLE_MCLK) * CYCLE_MCLK;
        if self.z80_time() < resume {
            self.z80_start = resume - self.z80.cycles * CYCLE_MCLK;
        }
        if self.driver_loaded || self.parked {
            return;
        }
        self.driver_loaded = Driver.is_loaded_in(&self.ram);
        self.parked = !self.driver_loaded;
        let stub = self.rom.get(CLEAR_STUB).unwrap_or_default();
        let rest = self.ram.strip_prefix(stub).unwrap_or(&self.ram);
        if self.parked && rest.iter().any(|byte| *byte != 0) {
            self.trap("reset released with a Z80 RAM image that is not the driver");
        }
    }

    pub fn request_bus(&mut self, requested: bool, time: i64) {
        if requested == self.requested {
            return;
        }
        self.run_z80_until(time);
        self.requested = requested;
        if self.released && !requested {
            self.start_z80(time);
        }
    }

    pub fn release_reset(&mut self, released: bool, time: i64) {
        if released == self.released {
            return;
        }
        self.run_z80_until(time);
        self.released = released;
        if !released {
            self.z80 = Z80::RESET;
            self.z80_start = time;
            self.driver_loaded = false;
            self.parked = false;
        } else if !self.requested {
            self.start_z80(time);
        }
    }

    pub fn is_bus_granted(&self) -> bool {
        self.requested && self.released
    }

    fn fm_status(&mut self, time: i64) -> u8 {
        let busy = if time < self.fm_busy_until { 0x80 } else { 0 };
        self.fm.expired_timers(time as u64) | busy
    }

    fn write_fm(&mut self, port: u8, value: u8, time: i64) {
        if port & 1 != 0 {
            let steps = round_up(time - self.frame_start, FM_BUSY_GRID_MCLK);
            self.fm_busy_until = self.frame_start + steps * FM_BUSY_GRID_MCLK + FM_BUSY_MCLK;
        }
        self.fm.write(port, value, time as u64);
    }

    pub fn write_psg(&mut self, value: u8, time: i64) {
        self.psg.write(value, time as u64);
    }

    fn write_bank(&mut self, value: u8) {
        self.bank = self.bank >> 1 | u16::from(value & 1) << 8;
    }

    fn write_ram(&mut self, address: u16, value: u8) {
        let address = address & RAM_MASK;
        let byte = &mut self.ram[usize::from(address)];
        if *byte == value {
            return;
        }
        *byte = value;
        if self.driver_loaded && Driver.is_translated_code(address) {
            self.trap(&format!("write into translated code at {address:04X}"));
        }
    }

    pub fn read_from_68000(&mut self, address: u16, time: i64) -> u8 {
        match address {
            0..0x4000 => self.ram[usize::from(address & RAM_MASK)],
            0x4000 => self.fm_status(time),
            0x4001..0x4004 => 0,
            _ => 0xFF,
        }
    }

    pub fn write_from_68000(&mut self, address: u16, value: u8, time: i64) {
        match address {
            0..0x4000 => self.write_ram(address, value),
            0x4000..0x4004 => self.write_fm((address & 3) as u8, value, time),
            0x6000..0x6100 => self.write_bank(value),
            _ => {}
        }
    }

    fn banked_address(&self, address: u16) -> u32 {
        u32::from(self.bank) << 15 | u32::from(address & 0x7FFF)
    }

    pub fn read_from_z80(&mut self, address: u16) -> u8 {
        match address {
            0..0x4000 => self.ram[usize::from(address & RAM_MASK)],
            0x4000..0x6000 if address & 3 == 0 => self.fm_status(self.z80_time()),
            0x6000..0x6100 => 0xFF,
            0x4000..0x8000 => self.trap(&format!("Z80 read of unmapped {address:04X}")),
            0x8000.. => {
                self.z80.cycles += BANKED_ACCESS_CYCLES;
                let address = self.banked_address(address);
                if address >= ROM_END {
                    self.trap(&format!("banked read of 68000 address {address:06X}"));
                }
                self.rom.get(address as usize).copied().unwrap_or(0xFF)
            }
        }
    }

    pub fn write_from_z80(&mut self, address: u16, value: u8) {
        match address {
            0..0x4000 => self.write_ram(address, value),
            0x4000..0x6000 => self.write_fm((address & 3) as u8, value, self.z80_time()),
            0x6000..0x6100 => self.write_bank(value),
            0x7F11 | 0x7F13 | 0x7F15 | 0x7F17 => self.write_psg(value, self.z80_time()),
            0x6100..0x8000 => {
                self.trap(&format!("Z80 write {value:02X} to unmapped {address:04X}"))
            }
            0x8000.. => {
                self.z80.cycles += BANKED_ACCESS_CYCLES;
                let address = self.banked_address(address);
                if address >= ROM_END {
                    self.trap(&format!("banked write to 68000 address {address:06X}"));
                }
            }
        }
    }

    /// Runs everything to `end` and fills `out` with the sound since the last frame. Returns its length.
    pub fn end_frame(&mut self, end: i64, out: &mut [[i16; 2]]) -> usize {
        self.run_z80_until(end);
        self.mixer.push_fm(self.fm.take_until(end as u64));
        self.mixer.push_psg(self.psg.take_until(end as u64));
        let count = self.mixer.render((end - self.frame_start) as u64, out);
        self.frame_start = end;
        if let Some(Err(problem)) = self.wav.as_mut().map(|wav| wav.write(&out[..count])) {
            eprintln!("ristar: the WAV file is incomplete: {problem}");
            self.wav = None;
        }
        count
    }
}

/// How many whole steps cover `time`, which is not negative.
fn round_up(time: i64, step: i64) -> i64 {
    (time + step - 1) / step
}
