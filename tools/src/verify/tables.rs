//! Which entries of a jump table the code before the jump can pick.

use std::collections::{BTreeMap, BTreeSet};

use ristar_translator::{EA, Insn, Mode, Op, Program};

use super::calls::{Code, Function};

/// Adds to the targets in db/tables.txt the functions a mask on the index leaves in reach.
pub fn widen(code: &mut Code, program: &Program) {
    let mut found: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for &site in code.targets.keys() {
        let owner = code
            .functions
            .values()
            .find(|function| function.insns.contains_key(&site));
        let picks = owner.and_then(|function| picked(function, site, program));
        let is_rom_function = |target: &i64| {
            code.functions
                .get(target)
                .is_some_and(|function| !function.ram)
        };
        found.insert(
            site,
            picks
                .into_iter()
                .flatten()
                .filter(is_rom_function)
                .collect(),
        );
    }
    let owned = |site: &i64| {
        code.functions
            .values()
            .any(|function| function.insns.contains_key(site))
    };
    let owned: BTreeSet<i64> = found.keys().copied().filter(owned).collect();
    code.targets.retain(|site, _| owned.contains(site));
    for (site, targets) in &mut code.targets {
        targets.extend(&found[site]);
    }
}

fn picked(function: &Function, site: i64, program: &Program) -> Option<Vec<i64>> {
    let operand = function.insns[&site].src?;
    if operand.mode == Mode::Ind {
        return loaded(function, site, operand.reg, program);
    }
    if operand.mode != Mode::Pcindex || operand.xareg {
        return None;
    }
    let offsets = index_offsets(function, site, &operand)?;
    let base = i64::from(operand.value);
    Some(
        offsets
            .iter()
            .map(|offset| (base + offset) & 0xFF_FFFF)
            .collect(),
    )
}

/// The instructions that always run just before `address`, nearest first.
fn straight_before<'a>(function: &'a Function, address: i64, count: usize) -> Vec<&'a Insn> {
    let mut found: Vec<&Insn> = Vec::new();
    let mut here = address;
    for (&before, insn) in function.insns.range(..address).rev().take(count) {
        let mut edges = function
            .successors
            .iter()
            .filter(|(_, to)| to.contains(&here));
        if edges.next().is_none_or(|(&from, _)| from != before) || edges.next().is_some() {
            break;
        }
        found.push(insn);
        here = before;
    }
    found
}

/// The offsets an index register can hold at `address`, when a mask bounds it.
fn index_offsets(function: &Function, address: i64, index: &EA) -> Option<BTreeSet<i64>> {
    if index.xlong {
        return None;
    }
    let mut shift = 0;
    for insn in straight_before(function, address, 8) {
        if matches!(insn.op, Op::Movem | Op::Exg) {
            return None;
        }
        let is_index = |operand: &EA| operand.mode == Mode::Dreg && operand.reg == index.xreg;
        if !insn.dst.as_ref().is_some_and(is_index) {
            continue;
        }
        let source = insn.src.filter(|_| insn.size >= 2)?;
        if insn.op == Op::Add && is_index(&source) {
            shift += 1;
        } else if matches!(insn.op, Op::Lsl | Op::Asl) && source.mode == Mode::Imm {
            shift += source.value;
        } else if insn.op == Op::Andi && source.mode == Mode::Imm {
            let mask = source.value & 0xFFFF;
            let values = (0..=mask).filter(|value| value & !mask == 0);
            return Some(
                values
                    .map(|value| i64::from((value << shift) as i16))
                    .collect(),
            );
        } else {
            return None;
        }
    }
    None
}

/// The targets of a jump through register `pointer`, loaded from a table of addresses or of distances.
fn loaded(function: &Function, site: i64, pointer: u8, program: &Program) -> Option<Vec<i64>> {
    let before = straight_before(function, site, 4);
    let load = before.first()?;
    let to_pointer = |insn: &Insn| insn.dst.is_some_and(|operand| operand.reg == pointer);
    let from_table = |insn: &Insn| {
        let source = insn
            .src
            .filter(|operand| operand.mode == Mode::Index && operand.reg == pointer);
        source.map(|index| (insn.addr, index))
    };
    let holds_addresses = load.op == Op::Movea && load.size == 4;
    if !to_pointer(load) || !(holds_addresses || (load.op == Op::Adda && load.size == 2)) {
        return None;
    }
    let ((loaded_at, index), table) = match (from_table(load), load.src?) {
        (Some(found), _) => (found, before.get(1)?),
        (None, register) if !holds_addresses && register.mode == Mode::Dreg => {
            let read = before.get(1).filter(|insn| {
                insn.op == Op::Move
                    && insn.size == 2
                    && insn.dst.is_some_and(|operand| {
                        operand.mode == Mode::Dreg && operand.reg == register.reg
                    })
            })?;
            (from_table(read)?, before.get(2)?)
        }
        _ => return None,
    };
    let base = table.src.filter(|operand| {
        table.op == Op::Lea
            && to_pointer(table)
            && matches!(operand.mode, Mode::Pcdisp | Mode::Absl | Mode::Absw)
    })?;
    if index.xareg {
        return None;
    }
    let base = i64::from(base.value & 0xFF_FFFF);
    let entry = |offset: &i64| {
        let place = base + i64::from(index.disp) + offset;
        if holds_addresses {
            program
                .image()
                .read(place, 4)
                .map(|address| address as i64 & 0xFF_FFFF)
        } else {
            let distance = program.image().read(place, 2)? as u16;
            Some((base + i64::from(distance.cast_signed())) & 0xFF_FFFF)
        }
    };
    Some(
        index_offsets(function, loaded_at, &index)?
            .iter()
            .filter_map(entry)
            .collect(),
    )
}
