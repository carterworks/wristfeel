//! One function that calls no other, and the paths through it.

use std::collections::{BTreeMap, BTreeSet};

use ristar_translator::{EA, Insn, Mode, Op};

use super::calls::{Function, operands};

pub struct Leaf<'a> {
    pub entry: i64,
    pub insns: &'a BTreeMap<i64, Insn>,
    pub edges: BTreeSet<(i64, i64)>,
    /// The head of each loop and the instruction that jumps back to it.
    pub loops: Vec<(i64, i64)>,
}

impl<'a> Leaf<'a> {
    pub fn new(entry: i64, function: &Function<'a>) -> Leaf<'a> {
        let successors = function.successors.iter();
        let edges = successors.flat_map(|(&from, to)| to.iter().map(move |&to| (from, to)));
        let mut leaf = Leaf {
            entry,
            insns: function.insns,
            edges: edges.collect(),
            loops: Vec::new(),
        };
        let backward = leaf.edges.iter().filter(|(from, to)| to <= from);
        let loops =
            backward.filter(|(from, to)| leaf.reachable(*to, &BTreeSet::new()).contains(from));
        leaf.loops = loops.map(|&(from, to)| (to, from)).collect();
        leaf
    }

    pub fn successors(&self, address: i64) -> impl Iterator<Item = i64> {
        self.edges
            .range((address, i64::MIN)..=(address, i64::MAX))
            .map(|&(_, to)| to)
    }

    pub fn predecessors(&self, address: i64) -> impl Iterator<Item = i64> {
        self.edges
            .iter()
            .filter(move |(_, to)| *to == address)
            .map(|&(from, _)| from)
    }

    pub fn reachable(&self, start: i64, without: &BTreeSet<(i64, i64)>) -> BTreeSet<i64> {
        let mut seen = BTreeSet::new();
        let mut work = vec![start];
        while let Some(address) = work.pop() {
            if seen.insert(address) {
                work.extend(
                    self.successors(address)
                        .filter(|&next| !without.contains(&(address, next))),
                );
            }
        }
        seen
    }

    /// The instructions between the head of a loop and its jump back.
    pub fn loop_body(&self, head: i64, back: i64) -> BTreeSet<i64> {
        let mut body = BTreeSet::from([head]);
        let mut work = vec![back];
        while let Some(address) = work.pop() {
            if body.insert(address) {
                work.extend(self.predecessors(address));
            }
        }
        body
    }

    /// Whether several jumps go back to `head`: counting one says nothing about the others.
    pub fn is_shared(&self, head: i64) -> bool {
        self.loops
            .iter()
            .filter(|(other, _)| *other == head)
            .count()
            > 1
    }
}

pub fn is_data_register(operand: &EA, register: u8) -> bool {
    operand.mode == Mode::Dreg && operand.reg == register
}

pub fn writes_data_register(insn: &Insn, register: u8) -> bool {
    if insn.op == Op::Movem {
        let mut registers = insn.extra.regs.iter().flatten();
        return insn.extra.to_mem == Some(false) && registers.any(|&other| other == register);
    }
    if insn.op == Op::Exg {
        return operands(insn).any(|operand| is_data_register(operand, register));
    }
    let only_reads = matches!(insn.op, Op::Cmp | Op::Cmpi | Op::Cmpm | Op::Tst | Op::Btst);
    let destination = insn.dst.filter(|_| !only_reads);
    destination.is_some_and(|operand| is_data_register(&operand, register))
}

/// The low word `insn` puts in `register`, when it is an immediate.
pub fn immediate_load(insn: &Insn, register: u8) -> Option<u16> {
    insn.dst
        .filter(|operand| is_data_register(operand, register))?;
    if insn.op == Op::Clr && insn.size >= 2 {
        return Some(0);
    }
    let source = insn.src.filter(|operand| operand.mode == Mode::Imm)?;
    let loads = insn.op == Op::Moveq || (insn.op == Op::Move && insn.size >= 2);
    loads.then_some(source.value as u16)
}
