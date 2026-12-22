//! How often each loop of a function can run.

use std::collections::{BTreeMap, BTreeSet};

use ristar_translator::{Flow, Insn, Op};

use super::chain::branch;
use super::leaf::{Leaf, immediate_load, writes_data_register};
use super::machine::Machine;

/// States of one instruction kept apart before they are joined.
const KEPT_APART: usize = 8;
const MOST_STEPS: usize = 200_000;

/// How often a loop jumps back in one run.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Count {
    #[default]
    Zero,
    One,
    Many,
}

impl Count {
    pub const ALL: [Count; 3] = [Count::Zero, Count::One, Count::Many];

    fn plus_one(self) -> Count {
        if self == Count::Zero {
            Count::One
        } else {
            Count::Many
        }
    }
}

/// How often each loop has jumped back, or none for a loop whose head has not run.
type Counts = Vec<Option<Count>>;

struct Walk<'a> {
    leaf: &'a Leaf<'a>,
    seen: BTreeMap<(i64, Counts), Seen>,
    work: Vec<(i64, Counts, Machine)>,
    /// The counts at the end of each kind of run.
    ends: BTreeSet<Counts>,
}

#[derive(Default)]
struct Seen {
    machines: Vec<Machine>,
    joined: bool,
}

impl Seen {
    /// Returns the machine to go on with, unless what was seen covers it.
    fn add(&mut self, machine: Machine) -> Option<Machine> {
        if self.machines.iter().any(|seen| seen.covers(&machine)) {
            return None;
        }
        if !self.joined && self.machines.len() < KEPT_APART {
            self.machines.push(machine.clone());
            return Some(machine);
        }
        let joined = self
            .machines
            .iter()
            .fold(machine, |joined, seen| joined.join(seen));
        self.joined = true;
        self.machines = vec![joined.clone()];
        Some(joined)
    }
}

impl Walk<'_> {
    fn go(&mut self, from: i64, to: i64, counts: &Counts, machine: Machine) {
        if !self.leaf.edges.contains(&(from, to)) {
            self.ends.insert(counts.clone());
            return;
        }
        let mut counts = counts.clone();
        for (count, &(head, back)) in counts.iter_mut().zip(&self.leaf.loops) {
            if head == to {
                let old = count.unwrap_or_default();
                *count = Some(if back == from { old.plus_one() } else { old });
            }
        }
        let seen = self.seen.entry((to, counts.clone())).or_default();
        if let Some(machine) = seen.add(machine) {
            self.work.push((to, counts, machine));
        }
    }

    /// Returns none for an instruction that goes on in a way this walk does not follow.
    fn step(
        &mut self,
        insn: &Insn,
        counts: &Counts,
        mut machine: Machine,
        rom: &[u8],
    ) -> Option<()> {
        let here = insn.addr;
        if let (Op::Bcc | Op::Dbcc | Op::Bra, Some((fall, taken))) = (insn.op, branch(insn)) {
            let condition = insn.cond.unwrap_or_default();
            if insn.op == Op::Bra {
                self.go(here, taken, counts, machine);
                return Some(());
            }
            for met in machine.outcomes(condition) {
                if insn.op == Op::Bcc || met {
                    let to = if insn.op == Op::Bcc && met {
                        taken
                    } else {
                        fall
                    };
                    self.go(here, to, counts, machine.clone());
                    continue;
                }
                let mut machine = machine.clone();
                let register = insn.dst.map_or(0, |operand| operand.reg);
                for ends in machine.count_down(register) {
                    self.go(
                        here,
                        if ends { fall } else { taken },
                        counts,
                        machine.clone(),
                    );
                }
            }
            return Some(());
        }
        let next: Vec<i64> = self.leaf.successors(here).collect();
        if insn.flow != Flow::Next && !next.is_empty() {
            return None;
        }
        if next.is_empty() {
            self.ends.insert(counts.clone());
            return Some(());
        }
        // A run that faults is not a valid one.
        if machine.run(insn, rom).is_ok() {
            for to in next {
                self.go(here, to, counts, machine.clone());
            }
        }
        Some(())
    }
}

/// The counts each loop can end with once its head has run, or none when that is not known.
fn possible_counts(leaf: &Leaf, rom: &[u8]) -> Option<Vec<BTreeSet<Count>>> {
    let entered = leaf
        .loops
        .iter()
        .map(|&(head, _)| (head == leaf.entry).then_some(Count::Zero));
    let mut walk = Walk {
        leaf,
        seen: BTreeMap::new(),
        work: vec![(leaf.entry, entered.collect(), Machine::unknown())],
        ends: BTreeSet::new(),
    };
    let mut steps = 0;
    while let Some((address, counts, machine)) = walk.work.pop() {
        steps += 1;
        if steps > MOST_STEPS {
            return None;
        }
        let insn = &leaf.insns[&address];
        if matches!(insn.op, Op::Divu | Op::Divs) {
            let Ok(divisor) = machine.clone().read(insn.src, 2, rom) else {
                continue;
            };
            if divisor.may_be_zero(16) {
                walk.ends.insert(counts.clone());
            }
        }
        walk.step(insn, &counts, machine, rom)?;
    }
    let of_loop = |index: usize| {
        walk.ends
            .iter()
            .filter_map(move |counts| counts[index])
            .collect()
    };
    Some((0..leaf.loops.len()).map(of_loop).collect())
}

/// The counts no run can give each loop.
pub fn impossible_counts(leaf: &Leaf, rom: &[u8]) -> Vec<BTreeSet<Count>> {
    let possible = possible_counts(leaf, rom);
    let loops = leaf.loops.iter().enumerate();
    let impossible = loops.map(|(index, &(head, back))| {
        let mut impossible = BTreeSet::new();
        if leaf.is_shared(head) {
            return impossible;
        }
        match counted_from_immediate(leaf, head, back) {
            None | Some(0) => {}
            Some(1) => impossible.extend([Count::Zero]),
            Some(_) => impossible.extend([Count::Zero, Count::One]),
        }
        let ends = possible
            .as_ref()
            .map(|possible| &possible[index])
            .filter(|ends| !ends.is_empty());
        if let Some(ends) = ends {
            impossible.extend(Count::ALL.iter().filter(|count| !ends.contains(count)));
        }
        impossible
    });
    impossible.collect()
}

/// How often at least a DBF jumps back whose counter only immediates set.
fn counted_from_immediate(leaf: &Leaf, head: i64, back: i64) -> Option<u16> {
    const NEVER: u8 = 1;
    let insn = &leaf.insns[&back];
    if insn.op != Op::Dbcc || insn.cond != Some(NEVER) || head == leaf.entry {
        return None;
    }
    let register = insn.dst?.reg;
    let body = leaf.loop_body(head, back);
    let runs_through = |&address: &i64| {
        let enters = address == head || leaf.predecessors(address).all(|from| body.contains(&from));
        let stays = address == back || leaf.successors(address).all(|to| body.contains(&to));
        let is_return = address != back && leaf.insns[&address].flow == Flow::Ret;
        let writes = address != back && writes_data_register(&leaf.insns[&address], register);
        enters && stays && !is_return && !writes
    };
    if !body.iter().all(runs_through) {
        return None;
    }
    let mut least = None;
    let mut seen = body.clone();
    let mut work: Vec<i64> = leaf
        .predecessors(head)
        .filter(|from| !body.contains(from))
        .collect();
    while let Some(address) = work.pop() {
        if !seen.insert(address) {
            continue;
        }
        let insn = &leaf.insns[&address];
        if let Some(value) = immediate_load(insn, register) {
            least = Some(least.map_or(value, |least: u16| least.min(value)));
        } else if writes_data_register(insn, register) || address == leaf.entry {
            return None;
        } else {
            work.extend(leaf.predecessors(address));
        }
    }
    least
}
