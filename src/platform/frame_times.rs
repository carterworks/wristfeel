//! How long the work of each frame took, and which part of it was slow.

use std::ffi::c_uint;
use std::fmt::Write;

use crate::frame_clock::FRAME_MCLK;
use crate::mixer::MASTER_CLOCK;
use crate::signals::clock_ms;

pub const FRAME_BUDGET_MS: f64 = FRAME_MCLK as f64 * 1000.0 / MASTER_CLOCK as f64;

/// What the window did in a frame. Must match `struct plat_frame_notes` in run.h.
#[repr(C)]
#[derive(Default)]
pub struct FrameNotes {
    pub audio_refills: c_uint,
    audio_dropped: c_uint,
    queued_before: c_uint,
    queued_after: c_uint,
    events: c_uint,
    events_ms: f64,
    present_ms: f64,
}

/// The processor time of the thread beside the time of day tells a busy frame from one in which the game
/// was not running, because another program had the processor or a call blocked.
#[derive(Clone, Copy)]
struct Moment {
    wall_ms: f64,
    cpu_ms: f64,
}

impl Moment {
    fn now() -> Self {
        Self {
            wall_ms: clock_ms(libc::CLOCK_MONOTONIC),
            cpu_ms: clock_ms(libc::CLOCK_THREAD_CPUTIME_ID),
        }
    }
}

pub struct FrameTimes {
    /// The first frame also loads the game, so it is not timed.
    started: Option<Moment>,
    write_ms: f64,
    frames: u32,
    slow_frames: u32,
    dropped_submits: u32,
    writes: u32,
    longest_frame: u32,
    work_ms: f64,
    longest_frame_ms: f64,
    longest_write_ms: f64,
}

impl FrameTimes {
    pub const NONE: Self = Self {
        started: None,
        write_ms: 0.0,
        frames: 0,
        slow_frames: 0,
        dropped_submits: 0,
        writes: 0,
        longest_frame: 0,
        work_ms: 0.0,
        longest_frame_ms: 0.0,
        longest_write_ms: 0.0,
    };

    pub fn measure_write(&mut self, write: impl FnOnce()) {
        let started = clock_ms(libc::CLOCK_MONOTONIC);
        write();
        let took = clock_ms(libc::CLOCK_MONOTONIC) - started;
        self.write_ms += took;
        self.writes += 1;
        self.longest_write_ms = self.longest_write_ms.max(took);
    }

    /// The work of a frame runs from the end of one wait for the sound device to the start of the next.
    pub fn start_work(&mut self) {
        self.started = Some(Moment::now());
    }

    /// Returns what the log should say about the frame.
    pub fn finish_work(&mut self, frame: u32, notes: &FrameNotes) -> String {
        let Some(started) = self.started else {
            return String::new();
        };
        let now = Moment::now();
        let work_ms = now.wall_ms - started.wall_ms;
        let cpu_ms = now.cpu_ms - started.cpu_ms;
        let queue = format!("{} -> {}", notes.queued_before, notes.queued_after);
        let mut lines = String::new();
        if notes.audio_refills > 0 {
            let _ = writeln!(
                lines,
                "frame {frame} audio refill: the device ran dry; queue {queue}"
            );
        }
        if work_ms > FRAME_BUDGET_MS {
            self.slow_frames += 1;
            let parts = Parts::new(work_ms, cpu_ms, self.write_ms, notes);
            let _ = writeln!(
                lines,
                "frame {frame} over budget: {work_ms:.2} ms, {parts}; audio queue {queue}"
            );
        }
        self.frames += 1;
        self.work_ms += work_ms;
        self.dropped_submits += notes.audio_dropped;
        if work_ms > self.longest_frame_ms {
            self.longest_frame_ms = work_ms;
            self.longest_frame = frame;
        }
        self.write_ms = 0.0;
        lines
    }

    pub fn totals(&self, refills: u32) -> String {
        format!(
            "# totals: {} frames timed, {refills} audio refill(s), {} frame(s) over budget (longest {:.2} ms at \
             frame {}), mean frame work {:.2} ms, {} audio submit(s) dropped on a full queue, {} session \
             write(s) (longest {:.3} ms)",
            self.frames,
            self.slow_frames,
            self.longest_frame_ms,
            self.longest_frame,
            self.work_ms / f64::from(self.frames.max(1)),
            self.dropped_submits,
            self.writes,
            self.longest_write_ms,
        )
    }
}

struct Parts {
    game: f64,
    not_running: f64,
    write: f64,
    picture: f64,
    events: f64,
    event_count: u32,
}

impl Parts {
    /// The time outside the measured calls, less the time the thread did not run, is the game's own work.
    /// A measured call that blocks keeps its time.
    fn new(work_ms: f64, cpu_ms: f64, write: f64, notes: &FrameNotes) -> Self {
        let (picture, events) = (notes.present_ms, notes.events_ms);
        let calls = write + picture + events;
        let outside_calls = work_ms - calls;
        let not_running = (outside_calls - cpu_ms)
            .max(0.0)
            .min(outside_calls.max(0.0));
        Self {
            game: outside_calls - not_running,
            not_running,
            write,
            picture,
            events,
            event_count: notes.events,
        }
    }

    fn slowest(&self) -> &'static str {
        let mut slowest = ("game work", self.game);
        for part in [
            (
                "not running (another program had the CPU)",
                self.not_running,
            ),
            ("session write", self.write),
            ("picture rebuild", self.picture),
            ("window event burst", self.events),
        ] {
            if part.1 > slowest.1 {
                slowest = part;
            }
        }
        slowest.0
    }
}

impl std::fmt::Display for Parts {
    fn fmt(&self, line: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            line,
            "mostly {} (game {:.2}, not running {:.2}, session write {:.3}, picture {:.2}, events {:.2} in {})",
            self.slowest(),
            self.game,
            self.not_running,
            self.write,
            self.picture,
            self.events,
            self.event_count,
        )
    }
}
