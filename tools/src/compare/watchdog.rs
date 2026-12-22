//! Ends the harness when a function runs on without calling it, which nothing else could stop.

use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use super::machine::Side;

const SECONDS: u32 = 60;

/// Counts up at each start and end of a run, so it is odd during one.
static RUNS: AtomicU64 = AtomicU64::new(0);
static STATE: AtomicU64 = AtomicU64::new(0);
static IS_REWRITE: AtomicU64 = AtomicU64::new(0);

pub fn state(number: u64) {
    STATE.store(number, Ordering::Relaxed);
}

pub fn running(side: Side) {
    IS_REWRITE.store(u64::from(side == Side::Rewrite), Ordering::Relaxed);
    RUNS.fetch_add(1, Ordering::Release);
}

pub fn idle() {
    RUNS.fetch_add(1, Ordering::Release);
}

pub fn start() {
    thread::spawn(|| {
        let mut run = 0;
        let mut seconds = 0;
        loop {
            thread::sleep(Duration::from_secs(1));
            let now = RUNS.load(Ordering::Acquire);
            seconds = if now == run && now % 2 == 1 {
                seconds + 1
            } else {
                0
            };
            run = now;
            if seconds == SECONDS {
                let is_rewrite = IS_REWRITE.load(Ordering::Relaxed) != 0;
                let side = if is_rewrite { "candidate" } else { "original" };
                println!("state token={}", STATE.load(Ordering::Relaxed));
                println!("  the {side} did not end within {SECONDS} seconds");
                println!("RESULT FAIL status=FAIL reason={side}_timeout");
                std::process::exit(1);
            }
        }
    });
}
