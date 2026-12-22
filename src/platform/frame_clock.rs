//! Runs the rest of the machine when the 68000's clock reaches the next line, interrupt or frame.

use std::mem;
use std::sync::atomic::Ordering;

use crate::abi::{self, FRAMES_DONE};
use crate::vdp::{FRAME_LINES, LINE_MCLK};

pub const FRAME_MCLK: i64 = FRAME_LINES * LINE_MCLK;
const CPU_CYCLE_MCLK: i64 = 7;
const REFRESH_MCLK: i64 = 128 * CPU_CYCLE_MCLK;

const LINE_AFTER_RESET: i64 = 229;
const MCLK_INTO_LINE_AFTER_RESET: i64 = 1004;
const RESET_EXCEPTION_MCLK: i64 = 40 * CPU_CYCLE_MCLK;

#[derive(Clone, Copy)]
enum Event {
    LineStart,
    VerticalInterrupt,
    FrameEnd,
}

/// The CPU's clock counts from the first line below the picture, where a frame starts here.
pub struct FrameClock {
    next_line: i64,
    is_interrupt_passed: bool,
    skips_interrupt: bool,
    is_interrupt_level_stale: bool,
}

impl FrameClock {
    /// The machine starts in the middle of a frame that is already past its interrupt.
    pub const RESET: Self = Self {
        next_line: 0,
        is_interrupt_passed: false,
        skips_interrupt: true,
        is_interrupt_level_stale: false,
    };

    pub fn reset(&mut self) {
        *self = Self::RESET;
        FRAMES_DONE.store(0, Ordering::Relaxed);
        let start = LINE_AFTER_RESET * LINE_MCLK + MCLK_INTO_LINE_AFTER_RESET;
        let now = start / CPU_CYCLE_MCLK * CPU_CYCLE_MCLK + RESET_EXCEPTION_MCLK;
        abi::with_cpu(|cpu| {
            cpu.cycles = now;
            cpu.irq = 0;
            cpu.refresh_deadline = (now / REFRESH_MCLK + 1) * REFRESH_MCLK;
        });
        self.set_next_stop();
    }

    /// Where two events fall together, the first of the list happens first.
    fn next_event(&self) -> (i64, Event) {
        let interrupt_at = abi::with_vdp(|vdp| vdp.interrupt_place());
        let events = [
            (self.next_line < FRAME_LINES)
                .then_some((self.next_line * LINE_MCLK, Event::LineStart)),
            (!self.is_interrupt_passed).then_some((interrupt_at, Event::VerticalInterrupt)),
        ];
        let end = (FRAME_MCLK, Event::FrameEnd);
        let next = events.into_iter().flatten().min_by_key(|(time, _)| *time);
        next.unwrap_or(end)
    }

    /// The refresh deadline is a stop too, but `m68k_refresh` charges for it after the interrupt
    /// test, at the instruction about to run.
    fn set_next_stop(&self) {
        let (time, _) = self.next_event();
        abi::with_cpu(|cpu| cpu.cycle_end = cpu.refresh_deadline.min(time));
    }

    pub fn note_stale_interrupt_level(&mut self) {
        self.is_interrupt_level_stale = true;
        abi::with_cpu(|cpu| cpu.cycle_end = cpu.cycles + 1);
    }

    pub fn catch_up(&mut self) {
        let mut is_stale = mem::take(&mut self.is_interrupt_level_stale);
        loop {
            let (time, event) = self.next_event();
            if time > abi::cpu_time() {
                break;
            }
            match event {
                Event::LineStart => is_stale |= self.start_line(),
                Event::VerticalInterrupt => is_stale |= self.interrupt(),
                Event::FrameEnd => self.end_frame(),
            }
        }
        if is_stale {
            abi::refresh_interrupt_level();
        }
        self.set_next_stop();
    }

    fn start_line(&mut self) -> bool {
        let line = self.next_line;
        self.next_line += 1;
        let requests_interrupt = abi::with_vdp(|vdp| vdp.start_line(line));
        if line == 0 {
            abi::read_pads();
        }
        requests_interrupt
    }

    fn interrupt(&mut self) -> bool {
        self.is_interrupt_passed = true;
        if mem::take(&mut self.skips_interrupt) {
            return false;
        }
        abi::with_vdp(|vdp| vdp.request_vertical_interrupt());
        true
    }

    fn end_frame(&mut self) {
        abi::finish_frame();
        FRAMES_DONE.fetch_add(1, Ordering::Relaxed);
        abi::with_cpu(|cpu| {
            cpu.cycles -= FRAME_MCLK;
            cpu.refresh_deadline -= FRAME_MCLK;
        });
        self.next_line = 0;
        self.is_interrupt_passed = false;
    }
}
