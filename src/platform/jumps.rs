//! The last jumps to computed addresses, for the trap report.

use std::cell::Cell;

use crate::game::OneThread;

const KEPT: usize = 32;

#[derive(Clone, Copy)]
pub struct Jump {
    pub from: u32,
    pub to: u32,
    pub kind: u8,
}

impl Jump {
    const NONE: Self = Self {
        from: 0,
        to: 0,
        kind: 0,
    };
}

static LAST: OneThread<[Cell<Jump>; KEPT]> =
    OneThread::new([const { Cell::new(Jump::NONE) }; KEPT]);
static COUNT: OneThread<Cell<u32>> = OneThread::new(Cell::new(0));

pub fn note(jump: Jump) {
    let count = COUNT.get();
    LAST[count as usize % KEPT].set(jump);
    COUNT.set(count.wrapping_add(1));
}

/// How many there were, and the last of them, oldest first.
pub fn last() -> (u32, Vec<Jump>) {
    let count = COUNT.get();
    let oldest = count.saturating_sub(KEPT as u32);
    let last = (oldest..count).map(|number| LAST[number as usize % KEPT].get());
    (count, last.collect())
}
