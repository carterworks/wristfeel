//! What is known about a function before any state of it is run.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ristar_translator::{Mode, Op};
use serde_json::{Value, json};

use super::callers::{Passed, passed_counters, passed_values};
use super::calls::Code;
use super::chain::{Known, branch};
use super::counts::{Count, impossible_counts};
use super::leaf::Leaf;

/// The loops the harness can track.
const MOST_LOOPS: usize = 64;

struct Divide {
    site: i64,
    /// The register that holds the divisor, when one does.
    register: Option<u8>,
    never_by_zero: bool,
}

struct Counter {
    register: u8,
    loops: Vec<usize>,
    passed: Passed,
}

pub struct Facts {
    impossible_counts: Vec<BTreeSet<Count>>,
    divides: Vec<Divide>,
    dead_insns: BTreeSet<i64>,
    dead_edges: BTreeSet<(i64, i64)>,
    counters: Vec<Counter>,
}

impl Facts {
    pub fn new(code: &Code, rom: &[u8], entry: i64) -> Result<Facts> {
        let function = code
            .functions
            .get(&entry)
            .context("not a function in the analysis")?;
        let leaf = Leaf::new(entry, function);
        ensure!(
            leaf.loops.len() <= MOST_LOOPS,
            "more than {MOST_LOOPS} loops"
        );
        let never_taken = never_taken(&leaf, rom);
        let live = leaf.reachable(entry, &never_taken);
        let dead_edges = leaf
            .edges
            .iter()
            .filter(|edge| never_taken.contains(edge) || !live.contains(&edge.0));
        let counters = passed_counters(&leaf).into_iter();
        Ok(Facts {
            impossible_counts: impossible_counts(&leaf, rom),
            divides: divides(&leaf, rom),
            dead_edges: dead_edges.copied().collect(),
            dead_insns: leaf
                .insns
                .keys()
                .filter(|address| !live.contains(address))
                .copied()
                .collect(),
            counters: counters
                .map(|(register, loops)| Counter {
                    register,
                    loops,
                    passed: passed_values(code, rom, entry, register),
                })
                .collect(),
        })
    }

    pub fn json(&self) -> Value {
        let loops = self.impossible_counts.iter();
        let unknown = self.counters.iter().flat_map(|counter| {
            let reasons = counter.passed.unknown.iter();
            reasons.map(|reason| format!("counter d{}: {reason}", counter.register))
        });
        json!({
            "impossible_counts": loops.map(|counts| Count::ALL.map(|count| counts.contains(&count))).collect::<Vec<_>>(),
            "divides": self.divides.iter().map(|divide| {
                json!([divide.site, divide.register.map_or(-1, i32::from), divide.never_by_zero])
            }).collect::<Vec<_>>(),
            "dead_insns": self.dead_insns,
            "dead_edges": self.dead_edges,
            "counters": self.counters.iter().map(|counter| {
                let loops = counter.loops.iter().fold(0_u64, |bits, index| bits | 1 << index);
                (counter.register, json!([counter.passed.values, loops]))
            }).collect::<BTreeMap<_, _>>(),
            "unknown": unknown.collect::<Vec<_>>(),
        })
    }
}

/// The ways out of conditional branches that no run takes.
fn never_taken(leaf: &Leaf, rom: &[u8]) -> BTreeSet<(i64, i64)> {
    let branches = leaf.insns.values().filter(|insn| insn.op == Op::Bcc);
    let never = branches.filter_map(|insn| {
        let (fall, taken) = branch(insn).filter(|(fall, taken)| fall != taken)?;
        let condition = insn.cond?;
        let flags = Known::before(leaf, rom, insn.addr).flags;
        let always = flags.first()?.meet(condition);
        let dead = (insn.addr, if always { fall } else { taken });
        let same = flags.iter().all(|flags| flags.meet(condition) == always);
        (same && leaf.edges.contains(&dead)).then_some(dead)
    });
    never.collect()
}

fn divides(leaf: &Leaf, rom: &[u8]) -> Vec<Divide> {
    let divides = leaf
        .insns
        .values()
        .filter(|insn| matches!(insn.op, Op::Divu | Op::Divs));
    let found = divides.filter_map(|insn| {
        let source = insn.src?;
        if source.mode == Mode::Imm && source.value & 0xFFFF != 0 {
            return None;
        }
        let register = (source.mode == Mode::Dreg).then_some(source.reg);
        let is_never_zero = |register| Known::before(leaf, rom, insn.addr).is_never_zero(register);
        Some(Divide {
            site: insn.addr,
            register,
            never_by_zero: register.is_some_and(is_never_zero),
        })
    });
    found.collect()
}
