//! Checks the sync points of the hand-written functions: the addresses where one lets an
//! interrupt in, besides its entry.

use std::collections::{BTreeMap, BTreeSet};

use crate::functions::Function;
use crate::m68k_core::Flow;
use crate::text::{Error, hex06};

use super::program::{Program, hardware_address, writes_sr};
use super::replacements::SyncLists;

/// The most master clocks a hand-written function may charge at once.
const MAX_LUMP_CLOCKS: i64 = 1120;

fn charged_cost(program: &Program, entry: i64, addr: i64) -> Result<i64, Error> {
    let cost = program.costs()[&addr];
    if cost.extra && cost.max_extra.is_none() {
        return Err(Error::new(format!(
            "function {}: instruction {} has a data-dependent extra this tool cannot bound; \
             make it a sync point",
            hex06(entry),
            hex06(addr)
        )));
    }
    Ok(cost.cost + cost.max_extra.unwrap_or(0))
}

/// Every loop must hold a sync point, and no path between two boundaries may cost too much.
fn check_lumps(
    program: &Program,
    function: &Function,
    boundaries: &BTreeSet<i64>,
) -> Result<(), Error> {
    let entry = function.entry;
    let name = hex06(entry);
    let successors: BTreeMap<i64, Vec<i64>> = program
        .function_graph(function)?
        .edges
        .into_iter()
        .map(|(addr, edges)| {
            let inside = edges.into_iter();
            (
                addr,
                inside
                    .filter(|target| !boundaries.contains(target))
                    .collect(),
            )
        })
        .collect();
    let calls = |addr: i64| matches!(function.insns[&addr].flow, Flow::Call | Flow::Callind);
    let mut worst: BTreeMap<i64, i64> = BTreeMap::new();
    let mut pending: Vec<i64> = successors.keys().copied().collect();
    while !pending.is_empty() {
        let mut waiting = Vec::new();
        for &addr in pending.iter().rev() {
            let after = &successors[&addr];
            if !after.iter().all(|next| worst.contains_key(next)) {
                waiting.push(addr);
                continue;
            }
            // A call ends the lump: the callee's entry is a sync point.
            let rest = after
                .iter()
                .filter(|_| !calls(addr))
                .map(|next| worst[next]);
            let total = charged_cost(program, entry, addr)? + rest.max().unwrap_or(0);
            worst.insert(addr, total);
        }
        if waiting.len() == pending.len() {
            return Err(Error::new(format!(
                "function {name}: a loop through {} has no sync point",
                hex06(pending[0])
            )));
        }
        waiting.reverse();
        pending = waiting;
    }
    let continuations = function
        .insns
        .keys()
        .filter(|&&addr| calls(addr))
        .flat_map(|addr| &successors[addr]);
    for start in boundaries.iter().chain(continuations) {
        let total = worst[start];
        if total > MAX_LUMP_CLOCKS {
            return Err(Error::new(format!(
                "function {name}: cost from {} to the next sync point, call or exit is {total} \
                 master clocks, more than {MAX_LUMP_CLOCKS} (add a sync point)",
                hex06(*start)
            )));
        }
    }
    Ok(())
}

fn check_function(
    program: &Program,
    function: &Function,
    sync: &BTreeSet<i64>,
) -> Result<(), Error> {
    let entry = function.entry;
    let name = hex06(entry);
    if sync.contains(&entry) {
        return Err(Error::new(format!(
            "function {name}: sync= lists the entry {name}; the entry is always a sync point \
             and is not listed"
        )));
    }
    for &point in sync {
        if !function.insns.contains_key(&point) {
            return Err(Error::new(format!(
                "function {name}: sync point {} is not an instruction start",
                hex06(point)
            )));
        }
        if program.is_entry(point) {
            return Err(Error::new(format!(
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
            return Err(Error::new(format!(
                "function {name}: instruction {} accesses hardware address {} but is not a \
                 sync point",
                hex06(addr),
                hex06(hardware)
            )));
        }
        if writes_sr(insn) {
            return Err(Error::new(format!(
                "function {name}: instruction {} writes SR but is not a sync point",
                hex06(addr)
            )));
        }
    }
    let mut boundaries = sync.clone();
    boundaries.insert(entry);
    check_lumps(program, function, &boundaries)
}

pub fn validate_sync_lists(program: &Program, sync_lists: &SyncLists) -> Result<Vec<i64>, Error> {
    let mut deferred = BTreeSet::new();
    for (&addr, points) in sync_lists {
        let function = program.functions().get(&addr).ok_or_else(|| {
            Error::new(format!(
                "replacements.txt: {} is no function in the ROM",
                hex06(addr)
            ))
        })?;
        let sync: BTreeSet<i64> = points.iter().copied().collect();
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
