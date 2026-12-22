//! The graphics chip as the 68000 sees it: its ports, registers, interrupts and write queue.

use crate::abi;
use crate::vdp_dma::Dma;
use crate::vdp_render::{COLOUR_INDEX, Picture};

pub const LINE_MCLK: i64 = 3420;
pub const FRAME_LINES: i64 = 262;
const CPU_CYCLE_MCLK: i64 = 7;
const PICTURE_LINES: i64 = 224;
const LAST_LINE: i64 = FRAME_LINES - 1;
const LAST_COUNTED_LINE: i64 = 0xEA;
/// How far into a line a colour change still shows on that line.
const RECOLOUR_MCLK: i64 = 860;

const DMA_BUSY: u16 = 0x02;
const IN_HBLANK: u16 = 0x04;
const IN_VBLANK: u16 = 0x08;
const VINT_HAPPENED: u16 = 0x80;
const QUEUE_FULL: u16 = 0x100;
const QUEUE_EMPTY: u16 = 0x200;

pub const COLOUR_BITS: u16 = 0x0EEE;
const SCROLL_BITS: u16 = 0x07FF;

const NARROW_SLOTS: [i64; 16] = [
    230, 510, 810, 970, 1130, 1450, 1610, 1770, 2090, 2250, 2410, 2730, 2890, 3050, 3350, 3370,
];
const WIDE_SLOTS: [i64; 18] = [
    352, 820, 948, 1076, 1332, 1460, 1588, 1844, 1972, 2100, 2356, 2484, 2612, 2868, 2996, 3124,
    3364, 3380,
];
const WIDE_SYNC_RUNS: [i64; 19] = [
    16, 17, 20, 20, 20, 18, 20, 20, 20, 19, 19, 20, 20, 20, 18, 20, 20, 20, 17,
];

/// Holds up to four writes, which reach memory only at certain times while a line is shown.
#[derive(Clone, Copy)]
struct WriteQueue {
    words: [u16; 4],
    done_at: [i64; 4],
    next: usize,
    last_used: i64,
}

impl WriteQueue {
    /// The CPU's clock starts again at each frame, which makes the old times useless.
    fn enter_frame(&mut self, now: i64) {
        if now < self.last_used {
            self.done_at = [0; 4];
        }
        self.last_used = now;
    }

    const fn oldest(&self) -> i64 {
        self.done_at[self.next]
    }

    const fn newest(&self) -> i64 {
        self.done_at[(self.next + 3) & 3]
    }
}

/// C reads the picture, so it must stay first.
#[repr(C)]
pub struct Vdp {
    pub picture: Picture,
    hint_counter: u8,
    status: u16,
    is_vint_pending: bool,
    is_hint_pending: bool,
    has_half_command: bool,
    pub code: u8,
    pub address: u16,
    address_latch: u16,
    hv_latch: Option<u16>,
    queue: WriteQueue,
    pub dma: Dma,
}

impl Vdp {
    pub const RESET: Self = Self {
        picture: Picture::RESET,
        hint_counter: 0,
        status: 0,
        is_vint_pending: false,
        is_hint_pending: false,
        has_half_command: false,
        code: 0,
        address: 0,
        address_latch: 0,
        hv_latch: None,
        queue: WriteQueue {
            words: [0; 4],
            done_at: [0; 4],
            next: 0,
            last_used: 0,
        },
        dma: Dma::RESET,
    };

    pub fn is_mode_5(&self) -> bool {
        self.picture.register_bit(1, 0x04)
    }

    fn is_display_on(&self) -> bool {
        self.picture.register_bit(1, 0x40)
    }

    pub fn is_blanking(&self) -> bool {
        self.is_in_vblank() || !self.is_display_on()
    }

    pub const fn is_in_vblank(&self) -> bool {
        self.status & IN_VBLANK != 0
    }

    pub const fn mark_dma_busy(&mut self) {
        self.status |= DMA_BUSY;
    }

    pub const fn last_queued(&self) -> u16 {
        self.queue.words[(self.queue.next + 3) & 3]
    }

    pub const fn next_queued(&self) -> u16 {
        self.queue.words[self.queue.next]
    }

    pub fn advance_address(&mut self) {
        let step = u16::from(self.picture.registers[15]);
        self.address = self.address.wrapping_add(step);
    }

    fn horizontal_counter(&self) -> i64 {
        if !self.is_mode_5() {
            return 0;
        }
        let place = abi::cpu_time() % LINE_MCLK;
        if self.picture.is_wide() {
            wide_horizontal_counter(place)
        } else {
            let count = (0x85 + place / 20) % 171;
            if count <= 0x93 { count } else { count + 0x55 }
        }
    }

    pub fn read_counters(&self) -> u16 {
        self.hv_latch.unwrap_or_else(|| {
            let line = shown_line(abi::cpu_time());
            let vertical = if line <= LAST_COUNTED_LINE {
                line
            } else {
                line - FRAME_LINES
            };
            (vertical << 8 | self.horizontal_counter()) as u16
        })
    }

    pub fn read_status(&mut self) -> u16 {
        let now = abi::cpu_time();
        self.queue.enter_frame(now);
        if self.dma.is_finished(now) {
            self.status &= !DMA_BUSY;
        }

        let hblank = if self.picture.is_wide() {
            228..872
        } else {
            280..860
        };
        let mut value = self.status;
        if hblank.contains(&(now % LINE_MCLK)) {
            value |= IN_HBLANK;
        }
        if !self.is_display_on() {
            value |= IN_VBLANK;
        }
        if now >= self.queue.newest() {
            value |= QUEUE_EMPTY;
        } else if now < self.queue.oldest() {
            value |= QUEUE_FULL;
        }

        self.has_half_command = false;
        value
    }

    fn may_interrupt_at_vblank(&self) -> bool {
        self.is_vint_pending && self.picture.register_bit(1, 0x20)
    }

    pub fn interrupt_level(&self) -> u8 {
        if self.may_interrupt_at_vblank() {
            6
        } else if self.is_hint_pending && self.picture.register_bit(0, 0x10) {
            4
        } else {
            0
        }
    }

    pub fn acknowledge_interrupt(&mut self) {
        if self.may_interrupt_at_vblank() {
            self.is_vint_pending = false;
            self.status &= !VINT_HAPPENED;
        } else {
            self.is_hint_pending = false;
        }
    }

    /// Where in the first line below the picture the vertical interrupt comes.
    pub fn interrupt_place(&self) -> i64 {
        if self.picture.is_wide() { 788 } else { 770 }
    }

    pub const fn request_vertical_interrupt(&mut self) {
        self.status |= VINT_HAPPENED;
        self.is_vint_pending = true;
    }

    fn count_line(&mut self) -> bool {
        if self.hint_counter > 0 {
            self.hint_counter -= 1;
            return false;
        }
        self.hint_counter = self.picture.registers[10];
        self.is_hint_pending = true;
        true
    }

    /// Counts lines from the first one below the picture. Returns whether the line requests an interrupt.
    pub fn start_line(&mut self, index: i64) -> bool {
        let start = index * LINE_MCLK;
        match shown_line(start) {
            PICTURE_LINES => {
                self.status &= !DMA_BUSY;
                self.status |= IN_VBLANK;
                self.set_dma_picture_lines();
                self.start_dma_line(start);
                self.count_line()
            }
            LAST_LINE => {
                self.hint_counter = self.picture.registers[10];
                self.status &= !IN_VBLANK;
                self.start_dma_line(start);
                false
            }
            line @ ..PICTURE_LINES => {
                self.start_dma_line(start);
                self.picture.draw_line(line as i32);
                self.count_line()
            }
            _ => false,
        }
    }

    /// Stops the CPU while the queue is full.
    fn queue_write(&mut self, now: i64) {
        if self.is_blanking() {
            return;
        }
        let (oldest, newest) = (self.queue.oldest(), self.queue.newest());
        if now < newest && now < oldest {
            let resumes_at = (oldest + CPU_CYCLE_MCLK - 1) / CPU_CYCLE_MCLK * CPU_CYCLE_MCLK;
            abi::hold_cpu_until(resumes_at);
        }
        let slots = if self.code & 0x06 == 0 { 2 } else { 1 };
        self.queue.done_at[self.queue.next] = self.write_done_at(now.max(newest), slots);
    }

    fn write_done_at(&self, start: i64, slots: usize) -> i64 {
        let places: &[i64] = if self.picture.is_wide() {
            &WIDE_SLOTS
        } else {
            &NARROW_SLOTS
        };
        let place = start % LINE_MCLK;
        let index = places.partition_point(|&slot| slot <= place) + slots - 1;
        let lines = (index / places.len()) as i64;
        start - place + lines * LINE_MCLK + places[index % places.len()]
    }

    pub fn write_word(&mut self, word: u16) {
        self.queue.words[self.queue.next] = word;
        self.queue.next = (self.queue.next + 1) & 3;

        match self.code & 0x0F {
            1 => {
                let [high, low] = word.to_be_bytes();
                self.picture.vram[usize::from(self.address)] = high;
                self.picture.vram[usize::from(self.address ^ 1)] = low;
            }
            3 => self.write_colour(word),
            5 => self.write_scroll(word),
            _ => {}
        }
        self.advance_address();
    }

    pub fn write_colour(&mut self, word: u16) {
        self.picture.cram[self.colour_index()] = word & COLOUR_BITS;
    }

    pub fn write_scroll(&mut self, word: u16) {
        let index = usize::from(self.address & 0x7E) >> 1;
        if let Some(entry) = self.picture.vsram.get_mut(index) {
            *entry = word & SCROLL_BITS;
        }
    }

    const fn colour_index(&self) -> usize {
        (self.address as usize & 0x7E) >> 1
    }

    /// Draws the line being shown again when its colours change early enough in it.
    fn recolour_shown_line(&mut self, issued: i64, written: i64) {
        let line = shown_line(issued);
        let since_line_start = written - (issued - issued % LINE_MCLK);
        if line < PICTURE_LINES && (0..=RECOLOUR_MCLK).contains(&since_line_start) {
            self.picture.recolour_if_last_drawn(line as i32);
        }
    }

    fn write_register(&mut self, index: usize, value: u8) {
        // Registers 11 to 23 do not exist in Mode 4; the game selects Mode 5 during boot.
        if index > 23 || index > 10 && !self.is_mode_5() {
            return;
        }
        let level = self.interrupt_level();
        let changed = value ^ self.picture.registers[index];
        self.picture.registers[index] = value;

        let selects_mode = index == 1 && changed & 0x04 != 0;
        let switches_latch = index == 0 && changed & 0x02 != 0 && self.is_mode_5();
        if selects_mode || switches_latch {
            self.hv_latch = None;
            if self.is_mode_5() && self.picture.register_bit(0, 0x02) {
                self.hv_latch = Some(self.read_counters());
            }
        }
        if index == 7 && changed & COLOUR_INDEX != 0 && self.is_mode_5() {
            let now = abi::cpu_time();
            self.recolour_shown_line(now, now);
        }
        if self.interrupt_level() != level {
            abi::interrupt_level_changed();
        }
    }

    pub fn write_control(&mut self, value: u16) {
        if self.has_half_command {
            self.has_half_command = false;
            self.address_latch = value << 14;
            self.address = self.address_latch | self.address & 0x3FFF;
            self.code = self.code & 0x03 | (value >> 2 & 0x3C) as u8;
            if self.code & 0x20 != 0 {
                self.start_dma();
            }
            return;
        }
        self.address = self.address_latch | value & 0x3FFF;
        self.code = self.code & 0x3C | (value >> 14) as u8;
        if value & 0xC000 == 0x8000 {
            self.write_register(usize::from(value >> 8 & 0x1F), value as u8);
        } else {
            self.has_half_command = self.is_mode_5();
        }
    }

    /// Whether the picture shows the colour about to be written, and it is a new one.
    fn changes_shown_colour(&self, value: u16) -> bool {
        let index = self.colour_index();
        self.code & 0x0F == 3
            && self.is_mode_5()
            && self.picture.cram[index] != value & COLOUR_BITS
            && (self.is_display_on()
                || index == usize::from(self.picture.registers[7] & COLOUR_INDEX))
    }

    pub fn write_data(&mut self, value: u16) {
        let now = abi::cpu_time();
        let recolours = self.changes_shown_colour(value);
        self.has_half_command = false;
        self.queue.enter_frame(now);
        self.queue_write(now);
        self.write_word(value);
        if recolours {
            self.recolour_shown_line(now, abi::cpu_time());
        }
        self.start_waiting_fill();
    }

    pub fn read_data(&mut self) -> u16 {
        self.has_half_command = false;
        // The chip leaves the bits that a memory does not have as they were in its queue.
        let mixed = |word: u16, bits: u16| word & bits | self.next_queued() & !bits;
        let data = match self.code & 0x1F {
            0x00 => {
                let even = usize::from(self.address & !1);
                u16::from_be_bytes([self.picture.vram[even], self.picture.vram[even + 1]])
            }
            0x04 => {
                let index = self.colour_index();
                let word = self.picture.vsram.get(index);
                mixed(*word.unwrap_or(&self.picture.vsram[0]), SCROLL_BITS)
            }
            0x08 => mixed(self.picture.cram[self.colour_index()], COLOUR_BITS),
            0x0C => mixed(
                u16::from(self.picture.vram[usize::from(self.address)]),
                0xFF,
            ),
            _ => 0,
        };
        self.advance_address();
        data
    }
}

/// The CPU's clock starts at the first line below the picture.
const fn shown_line(time: i64) -> i64 {
    (time / LINE_MCLK + PICTURE_LINES) % FRAME_LINES
}

fn wide_horizontal_counter(place: i64) -> i64 {
    match place {
        ..272 => 0xA5 + place / 16,
        272..280 => 0xB6,
        280..288 => 0xE4,
        652.. => (0xF8 + (place - 652) / 16) & 0xFF,
        _ => {
            let mut run_end = 288;
            let runs = WIDE_SYNC_RUNS.iter().take_while(|&&run| {
                run_end += run;
                run_end <= place
            });
            0xE5 + runs.count() as i64
        }
    }
}
