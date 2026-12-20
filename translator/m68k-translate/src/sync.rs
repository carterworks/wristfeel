//! The sync-list rules of hand-written functions (`validate_sync_lists` and
//! its helpers in `tools/translate.py`).
//!
//! A replaced function runs between sync points without the cycle-exact
//! scheduling of the translated code, so every stretch between sync points
//! must be bounded and free of hardware accesses, SR writes and loops.

use std::collections::{BTreeMap, BTreeSet};

use m68k_analysis::python::hex06;
use m68k_analysis::{Function, IndexMap};
use m68k_core::{Flow as Control, Insn};

use crate::error::{ErrorKind, TranslateError};
use crate::program::{Program, hardware_address, masked_target, writes_sr};
use crate::replacements::Replacements;

/// The most master clocks a stretch between sync points may cost
/// (`MAX_LUMP_CLOCKS`).
pub const MAX_LUMP_CLOCKS: i64 = 1120;

type Edges = IndexMap<i64, Vec<i64>>;

/// The strongly connected components of `edges` in the order Python's
/// `_components` yields them (Kosaraju: a depth-first post-order over the
/// sorted nodes, then reverse-graph searches in reverse post-order), because
/// the first cyclic component is the one the error names.
fn components(edges: &Edges) -> Vec<Vec<i64>> {
    let mut nodes: BTreeSet<i64> = edges.keys().copied().collect();
    for targets in edges.values() {
        nodes.extend(targets.iter().copied());
    }
    let successors = |node: i64| edges.get(&node).map_or(&[][..], Vec::as_slice);
    let mut order = Vec::with_capacity(nodes.len());
    let mut seen = BTreeSet::new();
    for &start in &nodes {
        if !seen.insert(start) {
            continue;
        }
        let mut stack = vec![(start, 0usize)];
        while let Some(top) = stack.last_mut() {
            let (node, position) = *top;
            let targets = successors(node);
            match targets[position..]
                .iter()
                .position(|target| !seen.contains(target))
            {
                Some(offset) => {
                    let target = targets[position + offset];
                    top.1 = position + offset + 1;
                    seen.insert(target);
                    stack.push((target, 0));
                }
                None => {
                    order.push(node);
                    stack.pop();
                }
            }
        }
    }
    let mut reverse: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for (&node, targets) in edges.iter() {
        for &target in targets {
            reverse.entry(target).or_default().push(node);
        }
    }
    let mut result = Vec::new();
    let mut assigned = BTreeSet::new();
    for &start in order.iter().rev() {
        if !assigned.insert(start) {
            continue;
        }
        let mut component = Vec::new();
        let mut stack = vec![start];
        while let Some(node) = stack.pop() {
            component.push(node);
            for &source in reverse.get(&node).map_or(&[][..], Vec::as_slice) {
                if assigned.insert(source) {
                    stack.push(source);
                }
            }
        }
        result.push(component);
    }
    result
}

fn is_cycle(component: &[i64], edges: &Edges) -> bool {
    match component {
        [node] => edges
            .get(node)
            .is_some_and(|targets| targets.contains(node)),
        _ => true,
    }
}

fn cycle_error(entry: i64, through: i64) -> TranslateError {
    TranslateError::sync_list(format!(
        "function {}: control-flow cycle through {} has no sync point",
        hex06(entry),
        hex06(through)
    ))
}

fn check_cycles(
    program: &Program,
    function: &Function,
    sync: &BTreeSet<i64>,
) -> Result<(), TranslateError> {
    let graph = program.function_graph(function)?;
    let mut edges = Edges::new();
    for (addr, successors) in graph.edges {
        if sync.contains(&addr) {
            continue;
        }
        let targets: Vec<i64> = successors
            .into_iter()
            .map(|(_, target)| target)
            .filter(|target| !sync.contains(target))
            .collect();
        if !targets.is_empty() {
            edges.insert(addr, targets);
        }
    }
    for component in components(&edges) {
        if is_cycle(&component, &edges) {
            let through = *component.iter().min().expect("a component is never empty");
            return Err(cycle_error(function.entry, through));
        }
    }
    Ok(())
}

fn lump_successors(
    function: &Function,
    insn: &Insn,
    sync: &BTreeSet<i64>,
) -> Result<Vec<i64>, TranslateError> {
    let insns = &function.insns;
    let next_addr = insn.addr + i64::from(insn.length);
    let mut successors = Vec::with_capacity(2);
    match insn.flow {
        Control::Next | Control::Cond => {
            if insns.contains_key(&next_addr) {
                successors.push(next_addr);
            }
            if insn.flow == Control::Cond {
                let target = masked_target(insn)?;
                if insns.contains_key(&target) {
                    successors.push(target);
                }
            }
        }
        Control::Jump => {
            let target = masked_target(insn)?;
            if insns.contains_key(&target) {
                successors.push(target);
            }
        }
        Control::Call
        | Control::Callind
        | Control::Jumpind
        | Control::Ret
        | Control::Rte
        | Control::Trap
        | Control::Stop
        | Control::Illegal => {}
    }
    successors.retain(|addr| !sync.contains(addr));
    Ok(successors)
}

fn key_error(addr: i64) -> TranslateError {
    TranslateError::new(ErrorKind::KeyError, addr.to_string())
}

fn insn_of(function: &Function, addr: i64) -> Result<&Insn, TranslateError> {
    function.insns.get(&addr).ok_or_else(|| key_error(addr))
}

fn charged_cost(program: &Program, entry: i64, addr: i64) -> Result<i64, TranslateError> {
    let cost = program.costs().get(&addr).ok_or_else(|| key_error(addr))?;
    if cost.extra && cost.max_extra.is_none() {
        return Err(TranslateError::sync_list(format!(
            "function {}: instruction {} has a data-dependent extra this tool cannot bound; \
             make it a sync point",
            hex06(entry),
            hex06(addr)
        )));
    }
    Ok(cost.cost + cost.max_extra.unwrap_or(0))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Color {
    Open,
    Done,
}

/// The most a run from `start` to the next sync point, call or exit costs
/// (`_lump_cost`), searching depth first as the Python does so that the
/// same error comes first.
fn lump_cost(
    program: &Program,
    function: &Function,
    sync: &BTreeSet<i64>,
    start: i64,
) -> Result<i64, TranslateError> {
    let mut color = BTreeMap::from([(start, Color::Open)]);
    let mut order = Vec::new();
    let mut stack = vec![(
        start,
        lump_successors(function, insn_of(function, start)?, sync)?,
        0usize,
    )];
    while let Some((addr, successors, position)) = stack.last_mut() {
        let mut pushed = None;
        while let Some(&successor) = successors.get(*position) {
            *position += 1;
            match color.get(&successor) {
                Some(Color::Open) => return Err(cycle_error(function.entry, successor)),
                Some(Color::Done) => {}
                None => {
                    color.insert(successor, Color::Open);
                    pushed = Some(successor);
                    break;
                }
            }
        }
        match pushed {
            Some(successor) => {
                let next = lump_successors(function, insn_of(function, successor)?, sync)?;
                stack.push((successor, next, 0));
            }
            None => {
                let addr = *addr;
                color.insert(addr, Color::Done);
                order.push(addr);
                stack.pop();
            }
        }
    }
    let mut best: BTreeMap<i64, i64> = BTreeMap::new();
    for addr in order {
        let total = charged_cost(program, function.entry, addr)?;
        let mut tail = 0;
        for successor in lump_successors(function, insn_of(function, addr)?, sync)? {
            tail = tail.max(best[&successor]);
        }
        best.insert(addr, total + tail);
    }
    Ok(best[&start])
}

fn check_function(
    program: &Program,
    function: &Function,
    sync: &BTreeSet<i64>,
) -> Result<(), TranslateError> {
    let entry = function.entry;
    let name = hex06(entry);
    if sync.contains(&entry) {
        return Err(TranslateError::sync_list(format!(
            "function {name}: sync= lists the entry {name}; the entry is always a sync point \
             and is not listed"
        )));
    }
    for &point in sync {
        if !function.insns.contains_key(&point) {
            return Err(TranslateError::sync_list(format!(
                "function {name}: sync point {} is not an instruction start",
                hex06(point)
            )));
        }
        if program.is_entry(point) {
            return Err(TranslateError::sync_list(format!(
                "function {name}: sync point {} is a function table entry; entering the \
                 hand-written body at an interior sync point is not supported",
                hex06(point)
            )));
        }
    }
    for (&addr, insn) in function.insns.iter() {
        if addr == entry || sync.contains(&addr) {
            continue;
        }
        if let Some(hardware) = hardware_address(insn) {
            return Err(TranslateError::sync_list(format!(
                "function {name}: instruction {} accesses hardware address {} but is not a \
                 sync point",
                hex06(addr),
                hex06(hardware)
            )));
        }
        if writes_sr(insn) {
            return Err(TranslateError::sync_list(format!(
                "function {name}: instruction {} writes SR but is not a sync point",
                hex06(addr)
            )));
        }
    }
    let mut boundaries = sync.clone();
    boundaries.insert(entry);
    check_cycles(program, function, &boundaries)?;
    let mut starts = boundaries.clone();
    for insn in function.insns.values() {
        if matches!(insn.flow, Control::Call | Control::Callind) {
            let continuation = insn.addr + i64::from(insn.length);
            if function.insns.contains_key(&continuation) {
                starts.insert(continuation);
            }
        }
    }
    for start in starts {
        let total = lump_cost(program, function, &boundaries, start)?;
        if total > MAX_LUMP_CLOCKS {
            return Err(TranslateError::sync_list(format!(
                "function {name}: cost from {} to the next sync point, call or exit is {total} \
                 master clocks, more than {MAX_LUMP_CLOCKS} (add a sync point)",
                hex06(start)
            )));
        }
    }
    Ok(())
}

/// Checks the sync list of every replaced function inside the image
/// (`validate_sync_lists`) and returns the deferred instructions: every
/// instruction of a replaced function but its entry and its sync points,
/// sorted.
///
/// Needs the costs of every body accounted in `program`.
///
/// # Errors
///
/// A `SyncListError` with the Python's message for the first replacement, in
/// address order, whose list names its entry or a point that is not an
/// interior instruction, leaves a hardware access or SR write out, leaves a
/// cycle without a sync point, or lets a stretch cost more than
/// [`MAX_LUMP_CLOCKS`] or an unbounded extra.
pub fn validate_sync_lists(
    program: &Program,
    replacements: &Replacements,
) -> Result<Vec<i64>, TranslateError> {
    let mut deferred = BTreeSet::new();
    for (&addr, item) in replacements.sorted_iter() {
        let Some(function) = program.functions().get(&addr) else {
            continue;
        };
        let sync: BTreeSet<i64> = item.sync.iter().flatten().copied().collect();
        check_function(program, function, &sync)?;
        deferred.extend(
            function
                .insns
                .keys()
                .copied()
                .filter(|&point| point != addr && !sync.contains(&point)),
        );
    }
    Ok(deferred.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::tests::{program_of, rom_with};
    use crate::program::{InstructionCost, ProgramStats};
    use crate::replacements::Replacement;

    fn edges(pairs: &[(i64, &[i64])]) -> Edges {
        pairs
            .iter()
            .map(|&(node, targets)| (node, targets.to_vec()))
            .collect()
    }

    fn validated(code: &[(usize, &[u16])], sync: &[i64]) -> Result<Vec<i64>, TranslateError> {
        let mut program = program_of(rom_with(code), &[(0x200, "hand")]);
        let function = program
            .functions()
            .get(&0x200)
            .expect("a function at 0x200")
            .clone();
        let body = program.function_body(&function).expect("a valid body");
        program.account(&body.stats, &body.costs);
        let mut replacements = Replacements::new();
        replacements.insert(
            0x200,
            Replacement {
                addr: 0x200,
                symbol: "hand".to_string(),
                sync: Some(sync.to_vec()),
            },
        );
        validate_sync_lists(&program, &replacements)
    }

    #[test]
    fn components_come_in_python_order() {
        let graph = edges(&[(1, &[2]), (2, &[1, 3]), (3, &[3]), (4, &[1])]);

        let found = components(&graph);

        assert_eq!(found, [vec![4], vec![1, 2], vec![3]]);
        assert!(is_cycle(&found[1], &graph));
        assert!(is_cycle(&found[2], &graph));
        assert!(!is_cycle(&found[0], &graph));
    }

    #[test]
    fn straight_code_defers_its_interior() {
        let deferred = validated(&[(0x200, &[0x4E71, 0x4E71, 0x4E75])], &[]).expect("valid");

        assert_eq!(deferred, [0x202, 0x204]);
    }

    #[test]
    fn sync_points_split_the_deferred_set() {
        let deferred = validated(&[(0x200, &[0x4E71, 0x4E71, 0x4E75])], &[0x202]).expect("valid");

        assert_eq!(deferred, [0x204]);
    }

    #[test]
    fn loops_need_a_sync_point() {
        // 0200: nop; 0202: nop; 0204: bra 0202
        let code: &[(usize, &[u16])] = &[(0x200, &[0x4E71, 0x4E71, 0x60FC])];

        let error = validated(code, &[]).expect_err("the loop 0202-0204 has no sync point");

        assert_eq!(
            error.message(),
            "function 000200: control-flow cycle through 000202 has no sync point"
        );
        assert_eq!(validated(code, &[0x204]), Ok(vec![0x202]));
    }

    #[test]
    fn sync_list_rules_have_python_messages() {
        let code: &[(usize, &[u16])] = &[(0x200, &[0x4E71, 0x46FC, 0x2700, 0x4E75])];

        let listed_entry = validated(code, &[0x200]).expect_err("entry listed");
        let not_start = validated(code, &[0x203]).expect_err("not a start");
        let sr_write = validated(code, &[]).expect_err("SR write");

        assert_eq!(
            listed_entry.message(),
            "function 000200: sync= lists the entry 000200; the entry is always a sync point \
             and is not listed"
        );
        assert_eq!(
            not_start.message(),
            "function 000200: sync point 000203 is not an instruction start"
        );
        assert_eq!(
            sr_write.message(),
            "function 000200: instruction 000202 writes SR but is not a sync point"
        );
        assert_eq!(sr_write.kind(), ErrorKind::SyncListError);
    }

    #[test]
    fn hardware_accesses_must_be_sync_points() {
        let code: &[(usize, &[u16])] = &[(0x200, &[0x4E71, 0x4A39, 0x00A1, 0x0001, 0x4E75])];

        let error = validated(code, &[]).expect_err("hardware access");

        assert_eq!(
            error.message(),
            "function 000200: instruction 000202 accesses hardware address A10001 but is not \
             a sync point"
        );
        assert!(validated(code, &[0x202]).is_ok());
    }

    #[test]
    fn long_stretches_are_refused() {
        let mut words = [0x80FCu16, 0x0003].repeat(6);
        words.push(0x4E75);

        let error = validated(&[(0x200, &words)], &[]).expect_err("six divides are too slow");

        assert!(
            error
                .message()
                .starts_with("function 000200: cost from 000200 to the next")
        );
        assert!(
            error
                .message()
                .ends_with("more than 1120 (add a sync point)")
        );
    }

    fn hand_at_0x200(sync: &[i64]) -> Replacements {
        let mut replacements = Replacements::new();
        replacements.insert(
            0x200,
            Replacement {
                addr: 0x200,
                symbol: "hand".to_string(),
                sync: Some(sync.to_vec()),
            },
        );
        replacements
    }

    #[test]
    fn unbounded_extras_must_be_sync_points() {
        let mut program = program_of(rom_with(&[(0x200, &[0x4E71, 0x4E71, 0x4E75])]), &[]);
        let unbounded = InstructionCost {
            cost: 28,
            extra: true,
            max_extra: None,
        };
        let bounded = InstructionCost {
            max_extra: Some(0),
            ..unbounded
        };
        program.account(
            &ProgramStats::default(),
            &[(0x200, bounded), (0x202, unbounded), (0x204, bounded)],
        );

        let error = validate_sync_lists(&program, &hand_at_0x200(&[]))
            .expect_err("0202 has an unbounded extra");

        assert_eq!(
            error.message(),
            "function 000200: instruction 000202 has a data-dependent extra this tool cannot \
             bound; make it a sync point"
        );
        // As in the Python, a sync point starts a stretch that charges its own
        // cost, so following the message's advice does not help.
        assert_eq!(
            validate_sync_lists(&program, &hand_at_0x200(&[0x202])),
            Err(error)
        );
    }

    #[test]
    fn interior_function_table_entries_cannot_be_sync_points() {
        // Without the prepared database the analysis does not split 0200 at
        // 0202, so the replacement at 0202 is an external wrapper inside it.
        let program = program_of(
            rom_with(&[(0x200, &[0x4E71, 0x4E71, 0x4E75])]),
            &[(0x200, "hand"), (0x202, "inner")],
        );

        let error = validate_sync_lists(&program, &hand_at_0x200(&[0x202]))
            .expect_err("0202 is a function table entry");

        assert_eq!(
            error.message(),
            "function 000200: sync point 000202 is a function table entry; entering the \
             hand-written body at an interior sync point is not supported"
        );
    }
}
