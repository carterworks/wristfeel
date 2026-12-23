//! The graphics chip's own copying: from the 68000's memory, within video memory, and fills.

use crate::abi;
use crate::bus;
use crate::vdp::{FRAME_LINES, LINE_MCLK, Vdp};

#[derive(Clone, Copy)]
enum Kind {
    BusToVram,
    BusToColoursOrScroll,
    Fill,
    Copy,
}

impl Kind {
    /// Units moved in one line: a word from the bus, or a byte of a fill or a copy.
    const fn units_per_line(self, is_blanking: bool, is_wide: bool) -> i64 {
        let [shown, blank] = match self {
            Self::BusToVram | Self::Copy => [[8, 9], [83, 102]],
            Self::BusToColoursOrScroll => [[16, 18], [161, 198]],
            Self::Fill => [[16, 18], [166, 204]],
        };
        let rates = if is_blanking { blank } else { shown };
        rates[is_wide as usize]
    }
}

#[derive(Clone, Copy)]
pub struct Dma {
    kind: Kind,
    units_left: i64,
    busy_until: i64,
    source: u16,
    line_start: i64,
    picture_lines: i64,
    is_fill_waiting: bool,
}

impl Dma {
    pub const RESET: Self = Self {
        kind: Kind::BusToVram,
        units_left: 0,
        busy_until: 0,
        source: 0,
        line_start: 0,
        picture_lines: 0,
        is_fill_waiting: false,
    };

    pub const fn is_finished(&self, now: i64) -> bool {
        self.units_left == 0 && now >= self.busy_until
    }
}

impl Vdp {
    fn dma_register_pair(&self, low: usize) -> u16 {
        u16::from_le_bytes([self.picture.registers[low], self.picture.registers[low + 1]])
    }

    fn load_dma_length(&mut self) {
        let length = i64::from(self.dma_register_pair(19));
        self.dma.units_left = if length == 0 { 0x1_0000 } else { length };
    }

    pub fn start_dma(&mut self) {
        if !self.picture.register_bit(1, 0x10) {
            return;
        }
        let mode = self.picture.registers[23] >> 6;
        if mode == 2 {
            self.dma.kind = Kind::Fill;
            self.dma.units_left = 0;
            self.dma.is_fill_waiting = true;
            self.dma.busy_until = i64::MAX;
            self.mark_dma_busy();
            return;
        }
        self.dma.kind = if mode == 3 {
            Kind::Copy
        } else if self.code & 0x06 == 0 {
            Kind::BusToVram
        } else {
            Kind::BusToColoursOrScroll
        };
        self.load_dma_length();
        self.dma.source = self.dma_register_pair(21);
        self.continue_dma(abi::cpu_time());
    }

    /// A fill starts when the word to fill with is written.
    pub fn start_waiting_fill(&mut self) {
        if self.dma.is_fill_waiting {
            self.load_dma_length();
            self.continue_dma(abi::cpu_time());
            self.dma.is_fill_waiting = false;
        }
    }

    pub fn set_dma_picture_lines(&mut self) {
        self.dma.picture_lines = match (self.is_mode_5(), self.picture.register_bit(1, 0x08)) {
            (false, _) => 192,
            (true, false) => 224,
            (true, true) => 240,
        };
    }

    pub fn start_dma_line(&mut self, line_start: i64) {
        self.dma.line_start = line_start;
        self.continue_dma(line_start);
    }

    /// Moves what fits before the end of the line, or of the vertical blank.
    fn continue_dma(&mut self, now: i64) {
        if self.dma.units_left == 0 {
            return;
        }
        let kind = self.dma.kind;
        let rate = kind.units_per_line(self.is_blanking(), self.picture.is_wide());
        let is_fill = matches!(kind, Kind::Fill);
        let start = if is_fill && self.dma.is_fill_waiting {
            now + 2 * (LINE_MCLK / rate)
        } else {
            now
        };
        let limit = if self.is_in_vblank() {
            (FRAME_LINES - self.dma.picture_lines - 1) * LINE_MCLK
        } else {
            self.dma.line_start + LINE_MCLK
        };
        let limit = limit.max(start);
        let fit = (limit - start) * rate / LINE_MCLK;
        let units = fit.min(self.dma.units_left);
        let end = if units < fit {
            start + units * LINE_MCLK / rate
        } else {
            limit
        };

        match kind {
            Kind::BusToVram | Kind::BusToColoursOrScroll => abi::hold_cpu_until(end),
            Kind::Fill | Kind::Copy => {
                self.mark_dma_busy();
                self.dma.busy_until = end;
            }
        }
        if units == 0 {
            return;
        }
        match kind {
            Kind::BusToVram | Kind::BusToColoursOrScroll => self.move_from_bus(units),
            Kind::Fill => self.fill(units),
            Kind::Copy => self.copy(units),
        }
        self.dma.units_left -= units;
        if self.dma.units_left == 0 {
            self.finish_dma();
        }
    }

    fn finish_dma(&mut self) {
        let end = self
            .dma_register_pair(21)
            .wrapping_add(self.dma_register_pair(19));
        let [low, high] = end.to_le_bytes();
        self.picture.registers[19..23].copy_from_slice(&[0, 0, low, high]);
    }

    fn move_from_bus(&mut self, words: i64) {
        let bank = u32::from(self.picture.registers[23]);
        for _ in 0..words {
            let within_bank = u32::from(self.dma.source) << 1;
            let address = match bank >> 4 {
                0..=3 | 5 => bank << 17 | within_bank,
                _ => 0xE0_0000 | within_bank & 0xFFFF,
            };
            self.dma.source = self.dma.source.wrapping_add(1);
            self.write_word(bus::read_word(address));
        }
    }

    fn fill(&mut self, bytes: i64) {
        let [byte, _] = self.last_queued().to_be_bytes();
        let word = self.next_queued();
        for _ in 0..bytes {
            match self.code & 0x0F {
                1 => self.picture.vram[usize::from(self.address)] = byte,
                3 => self.write_colour(word),
                5 => self.write_scroll(word),
                _ => {}
            }
            self.advance_address();
        }
    }

    fn copy(&mut self, bytes: i64) {
        if self.code & 0x10 == 0 {
            return;
        }
        for _ in 0..bytes {
            let byte = self.picture.vram[usize::from(self.dma.source)];
            self.picture.vram[usize::from(self.address)] = byte;
            self.dma.source = self.dma.source.wrapping_add(1);
            self.advance_address();
        }
    }
}
