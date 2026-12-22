//! Finds the functions of the program: everything reachable from the vectors and the database.

use std::collections::{BTreeMap, BTreeSet};

use crate::database::Database;
use crate::m68k_core::{Flow, Image, Insn, decode, mask};
use crate::text::{Error, content_lines, parse_hex};

const VECTORS: std::ops::Range<i64> = 4..0x100;

pub struct Function {
    pub entry: i64,
    /// Every instruction reachable from the entry without passing the entry of another function.
    pub insns: BTreeMap<i64, Insn>,
}

pub struct Analysis {
    pub image: Image,
    pub functions: BTreeMap<i64, Function>,
}

/// The addresses in `text`, whose lines hold `labels` fields before them.
fn listed_addresses(file: &str, text: &str, labels: usize) -> Result<Vec<i64>, Error> {
    let mut found = Vec::new();
    for (number, line) in content_lines(text) {
        for field in line.split_whitespace().skip(labels) {
            let address = parse_hex(field)
                .map_err(|error| Error::new(format!("{file}:{number}: {error}")))?;
            found.push(address);
        }
    }
    Ok(found)
}

fn is_code(image: &Image, address: i64) -> bool {
    address % 2 == 0 && image.contains(address)
}

fn masked_target(insn: &Insn) -> Option<i64> {
    insn.target.map(|target| i64::from(mask(target)))
}

fn next_address(insn: &Insn) -> i64 {
    insn.addr + i64::from(insn.length)
}

/// Where control goes after `insn` without a call.
fn successors(insn: &Insn) -> impl Iterator<Item = i64> {
    let falls_through = matches!(
        insn.flow,
        Flow::Next | Flow::Cond | Flow::Call | Flow::Callind
    );
    let target = matches!(insn.flow, Flow::Cond | Flow::Jump)
        .then(|| masked_target(insn))
        .flatten();
    falls_through
        .then(|| next_address(insn))
        .into_iter()
        .chain(target)
}

fn discover(image: &Image, mut entries: BTreeSet<i64>) -> BTreeSet<i64> {
    let mut stack: Vec<i64> = entries.iter().copied().collect();
    let mut visited = BTreeSet::new();
    while let Some(address) = stack.pop() {
        if !visited.insert(address) {
            continue;
        }
        let insn = decode(&image.flat, address);
        let segment = image.segment_index_of(address);
        for next in successors(&insn).filter(|&next| is_code(image, next)) {
            if image.segment_index_of(next) != segment {
                entries.insert(next);
            }
            stack.push(next);
        }
        if insn.flow == Flow::Call
            && let Some(target) = masked_target(&insn).filter(|&target| is_code(image, target))
        {
            entries.insert(target);
            stack.push(target);
        }
    }
    entries
}

fn walk(image: &Image, entries: &BTreeSet<i64>, entry: i64) -> Function {
    let mut insns = BTreeMap::new();
    let mut stack = vec![entry];
    while let Some(address) = stack.pop() {
        if insns.contains_key(&address) || (address != entry && entries.contains(&address)) {
            continue;
        }
        let insn = decode(&image.flat, address);
        stack.extend(successors(&insn).filter(|&next| is_code(image, next)));
        insns.insert(address, insn);
    }
    Function { entry, insns }
}

pub fn analyze(
    image: Image,
    database: &Database,
    extra_entries: impl IntoIterator<Item = i64>,
) -> Result<Analysis, Error> {
    let mut entries: BTreeSet<i64> = VECTORS
        .step_by(4)
        .filter_map(|vector| image.read_long(vector))
        .map(|address| i64::from(mask(i64::from(address))))
        .collect();
    entries.extend(listed_addresses("entries.txt", &database.entries, 0)?);
    entries.extend(listed_addresses("indirect.txt", &database.indirect, 2)?);
    entries.extend(listed_addresses("tables.txt", &database.tables, 2)?);
    entries.extend(extra_entries);
    entries.retain(|&address| is_code(&image, address));
    let entries = discover(&image, entries);
    let mut functions: BTreeMap<i64, Function> = entries
        .iter()
        .map(|&entry| (entry, walk(&image, &entries, entry)))
        .collect();
    let mut pending = listed_addresses("unproven.txt", &database.unproven, 0)?;
    while let Some(entry) = pending.pop() {
        if functions.contains_key(&entry) || !is_code(&image, entry) {
            continue;
        }
        let function = walk(&image, &entries, entry);
        let calls = function
            .insns
            .values()
            .filter(|insn| insn.flow == Flow::Call);
        pending.extend(calls.filter_map(masked_target));
        functions.insert(entry, function);
    }
    Ok(Analysis { image, functions })
}
