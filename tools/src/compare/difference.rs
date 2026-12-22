//! Finds what a rewrite did differently.

use super::case::ExitKind;
use super::cpu::{self, Class, Cpu};
use super::machine::{Run, Stop};

/// An interrupt must not wait longer than this for the next sync point.
pub const LONGEST_WAIT: i64 = 1120;

/// A sync point, or the end when there is no index.
#[derive(Clone, Copy)]
pub struct Moment {
    pub index: Option<usize>,
    pub pc: u32,
}

pub enum Difference {
    SyncAddress {
        at: Moment,
        rewrite: u32,
    },
    ExtraSync(Moment),
    MissingSync(Moment),
    Field(Moment, cpu::Difference),
    Time {
        at: Moment,
        original: i64,
        rewrite: i64,
    },
    Ram(Moment),
    /// The original itself has too much time between two sync points, or before its end.
    LongWait {
        from: u32,
        to: u32,
        clocks: i64,
    },
    RewriteStopped(Stop),
    ExtraRead(u32),
    ExitKind,
    ExitTarget,
}

pub fn long_wait(original: &Run) -> Option<Difference> {
    let Some(last) = original.syncs.last() else {
        return Some(Difference::MissingSync(Moment {
            index: Some(0),
            pc: 0,
        }));
    };
    let wait = |from: u32, to: u32, clocks: i64| {
        let is_long = !(0..=LONGEST_WAIT).contains(&clocks);
        is_long.then_some(Difference::LongWait { from, to, clocks })
    };
    let pairs = original.syncs.windows(2);
    let mut waits = pairs.filter_map(|pair| {
        wait(
            pair[0].pc,
            pair[1].pc,
            pair[1].cpu.cycles - pair[0].cpu.cycles,
        )
    });
    waits.next().or_else(|| {
        // Nothing follows a divide by zero, where the game ends.
        let is_end = original.exit.kind == ExitKind::DivideByZero;
        let left = original.cpu.time() - last.cpu.cycles;
        wait(last.pc, 0, left).filter(|_| !is_end)
    })
}

pub fn difference(original: &Run, rewrite: &Run) -> Option<Difference> {
    sync_difference(original, rewrite)
        .or_else(|| exit_difference(original, rewrite))
        .or_else(|| rewrite.extra_read.map(Difference::ExtraRead))
}

fn sync_difference(original: &Run, rewrite: &Run) -> Option<Difference> {
    for (index, (one, other)) in original.syncs.iter().zip(&rewrite.syncs).enumerate() {
        let at = Moment {
            index: Some(index),
            pc: one.pc,
        };
        if one.pc != other.pc {
            return Some(Difference::SyncAddress {
                at,
                rewrite: other.pc,
            });
        }
        let found = cpu_difference(&one.cpu, &other.cpu, one.ram_sums == other.ram_sums, at);
        if found.is_some() {
            return found;
        }
    }
    let (count, others) = (original.syncs.len(), rewrite.syncs.len());
    let first = |run: &Run, index: usize| Moment {
        index: Some(index),
        pc: run.syncs[index].pc,
    };
    if others > count {
        Some(Difference::ExtraSync(first(rewrite, count)))
    } else if count > others {
        Some(Difference::MissingSync(first(original, others)))
    } else {
        None
    }
}

fn cpu_difference(
    original: &Cpu,
    rewrite: &Cpu,
    is_ram_same: bool,
    at: Moment,
) -> Option<Difference> {
    if original == rewrite && is_ram_same {
        return None;
    }
    let field = |class| {
        let found = original.difference(rewrite, class);
        found.map(|difference| Difference::Field(at, difference))
    };
    field(Class::Register)
        .or_else(|| field(Class::Flag))
        .or_else(|| {
            let (original, rewrite) = (original.cycles, rewrite.cycles);
            (original != rewrite).then_some(Difference::Time {
                at,
                original,
                rewrite,
            })
        })
        .or_else(|| (!is_ram_same).then_some(Difference::Ram(at)))
        .or_else(|| field(Class::Other))
}

fn exit_difference(original: &Run, rewrite: &Run) -> Option<Difference> {
    let (one, other) = (original.exit, rewrite.exit);
    if one.kind != other.kind {
        return Some(Difference::ExitKind);
    }
    if one.target != other.target {
        return Some(Difference::ExitTarget);
    }
    // The game ends there, so nobody sees what is left.
    if one.kind == ExitKind::DivideByZero {
        return None;
    }
    let end = |run: &Run| {
        let mut cpu = run.cpu.settled();
        if run.exit.kind != ExitKind::Return {
            (cpu.pc, cpu.jump_from, cpu.jump_kind) = (0, 0, 0);
        }
        cpu
    };
    let is_ram_same = original.ram.bytes() == rewrite.ram.bytes();
    let at = Moment { index: None, pc: 0 };
    cpu_difference(&end(original), &end(rewrite), is_ram_same, at)
}
