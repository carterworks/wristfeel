//! Static recovery of the tables behind indirect jumps and calls, a port of
//! `tools/m68k/jumptables.py`.
//!
//! The 68000 has no PC-relative long branch, so the game dispatches through
//! tables in ROM: 16-bit offsets from the table address, short branch
//! instructions, or 32-bit code addresses. The index always comes from RAM,
//! so a table is walked entry by entry and ends at the first entry that cannot
//! be one; every rule fails closed.

use std::collections::{BTreeMap, HashMap};

use m68k_core::{EA, Flow, Insn, Mode, Op};

use crate::analysis::Analysis;
use crate::json::Json;
use crate::ordered::IndexMap;

const BARRIERS: [Flow; 8] = [
    Flow::Jump,
    Flow::Ret,
    Flow::Rte,
    Flow::Trap,
    Flow::Stop,
    Flow::Illegal,
    Flow::Call,
    Flow::Callind,
];
const ENTRY_FLOWS: [Flow; 4] = [Flow::Jump, Flow::Cond, Flow::Ret, Flow::Rte];
/// The most entries a table may have when no compare bounds it.
pub const MAX_ENTRIES: i64 = 4096;
/// The most instructions a plausible target may run before a jump, return or trap.
pub const MAX_STRAIGHT_RUN: usize = 64;
/// The branch-table strides tried, in order, when the index scale is unknown.
pub const ENTRY_STRIDES: [i64; 3] = [4, 2, 6];

/// What a recovered table holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TableKind {
    /// 16-bit offsets from the table address.
    Offset,
    /// Branch instructions executed in place.
    Branch,
    /// 32-bit code addresses.
    Long,
    /// The targets of an object-script walk (database only).
    Walk,
    /// Every instruction start of a code range (database only).
    Range,
    /// Constant routine addresses (database only).
    Const,
}

impl TableKind {
    /// The Python spelling, as `analysis.json` writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            TableKind::Offset => "offset",
            TableKind::Branch => "branch",
            TableKind::Long => "long",
            TableKind::Walk => "walk",
            TableKind::Range => "range",
            TableKind::Const => "const",
        }
    }
}

/// How a table was found: the scanner's class of an indirect site
/// (`Analysis.indirect_classes`), or `db` for a table from the database.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Idiom {
    /// `a`: an offset table was recovered.
    OffsetTable,
    /// `b`: a branch table was recovered.
    BranchTable,
    /// `c`: a long address table was recovered.
    LongTable,
    /// `d`: the jump register does not come from a recognised table load.
    UntracedRegister,
    /// `e`: a table shape was recognised but no entry was plausible, or the
    /// addressing mode is not a table idiom.
    Unrecovered,
    /// `db`: the table comes from `indirect_sites.txt`, never a site class.
    Db,
}

impl Idiom {
    /// The code the Python writes: `a` to `e`, or `db`.
    pub fn code(self) -> &'static str {
        match self {
            Idiom::OffsetTable => "a",
            Idiom::BranchTable => "b",
            Idiom::LongTable => "c",
            Idiom::UntracedRegister => "d",
            Idiom::Unrecovered => "e",
            Idiom::Db => "db",
        }
    }
}

/// A recovered jump table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// Address of the indirect jump or call.
    pub site: i64,
    /// Address of the table's first entry.
    pub base: i64,
    /// What the entries hold.
    pub kind: TableKind,
    /// How the table was found: a recovered idiom (`a`, `b`, `c`) or `db`.
    pub idiom: Idiom,
    /// Bytes per entry, or the index scale for an offset table.
    pub stride: i64,
    /// The code addresses the table reaches, in entry order.
    pub targets: Vec<i64>,
    /// Why the scan stopped, in the Python's words.
    pub bound: String,
}

impl Table {
    /// The table as `Table.to_json()` writes it into `analysis.json`.
    pub fn to_json(&self) -> Json {
        Json::object(vec![
            ("site", Json::int(self.site)),
            ("base", Json::int(self.base)),
            ("kind", Json::str(self.kind.as_str())),
            ("idiom", Json::str(self.idiom.code())),
            ("stride", Json::int(self.stride)),
            ("targets", Json::ints(self.targets.iter().copied())),
            ("bound", Json::str(&self.bound)),
        ])
    }
}

/// A scanned table; the caller fills in the site.
fn recovered(base: i64, shape: (TableKind, Idiom, i64), targets: Vec<i64>, bound: String) -> Table {
    let (kind, idiom, stride) = shape;
    Table {
        site: 0,
        base,
        kind,
        idiom,
        stride,
        targets,
        bound,
    }
}

struct Checker<'a> {
    analysis: &'a Analysis,
    targets: HashMap<i64, bool>,
}

impl Checker<'_> {
    fn plausible_target(&mut self, addr: i64) -> bool {
        let addr = addr & 0xFF_FFFF;
        if let Some(&cached) = self.targets.get(&addr) {
            return cached;
        }
        let result = self.check(addr);
        self.targets.insert(addr, result);
        result
    }

    fn check(&self, addr: i64) -> bool {
        let image = &self.analysis.image;
        if addr % 2 != 0 || !image.contains(addr) {
            return false;
        }
        let mut position = addr;
        for _ in 0..MAX_STRAIGHT_RUN {
            if !image.contains(position) {
                return false;
            }
            let insn = self.analysis.insn_at(position);
            if insn.flow == Flow::Illegal {
                return false;
            }
            if matches!(
                insn.flow,
                Flow::Jump | Flow::Ret | Flow::Rte | Flow::Jumpind | Flow::Trap | Flow::Stop
            ) {
                return true;
            }
            position += insn.length as i64;
        }
        true
    }

    fn entry_problem(&self, addr: i64, length: i64) -> bool {
        let code_map = &self.analysis.code_map;
        let at = |position: i64| code_map.get(position as usize).copied().unwrap_or(0);
        (0..length).step_by(2).any(|offset| at(addr + offset) == 2)
            || (2..length).step_by(2).any(|offset| at(addr + offset) == 1)
    }
}

/// Sign-extends the low 16 bits of `value` (which must be below 0x10000).
pub fn signed_word(value: i64) -> i64 {
    if value & 0x8000 != 0 {
        value - 0x10000
    } else {
        value
    }
}

/// Whether `operand` is data register `reg`; `None` is not.
pub fn is_dreg(operand: Option<&EA>, reg: u8) -> bool {
    operand.is_some_and(|ea| ea.mode == Mode::Dreg && ea.reg == reg)
}

/// Whether `insn` writes data register `reg`, as destination or in a MOVEM load.
pub fn writes_dreg(insn: &Insn, reg: u8) -> bool {
    if is_dreg(insn.dst.as_ref(), reg) {
        return true;
    }
    if insn.op == Op::Movem && !insn.extra.to_mem.unwrap_or(false) {
        return insn
            .extra
            .regs
            .as_ref()
            .is_some_and(|regs| regs.contains(&reg));
    }
    false
}

/// Whether `insn`'s destination is address register `reg`.
pub fn writes_areg(insn: &Insn, reg: u8) -> bool {
    insn.dst
        .as_ref()
        .is_some_and(|dst| dst.mode == Mode::Areg && dst.reg == reg)
}

fn immediate_count(insn: &Insn) -> i64 {
    match &insn.src {
        Some(src) if src.mode == Mode::Imm => src.value as i64,
        _ => 0,
    }
}

/// Walks back from the end of `before` (or from `end`, an exclusive index) and
/// multiplies up the doublings, shifts and immediate multiplies applied to data
/// register `reg` before its definition.
///
/// Returns the scale factor and whether any scaling instruction was seen. A
/// control-flow barrier ends the walk with `(factor, false)`.
pub fn infer_scale(before: &[&Insn], reg: u8, end: Option<usize>) -> (i64, bool) {
    let before = match end {
        Some(end) => &before[..end.min(before.len())],
        None => before,
    };
    let mut factor = 1;
    let mut scaled = false;
    for insn in before.iter().rev() {
        if BARRIERS.contains(&insn.flow) {
            return (factor, false);
        }
        if insn.op == Op::Add && is_dreg(insn.src.as_ref(), reg) && is_dreg(insn.dst.as_ref(), reg)
        {
            factor *= 2;
            scaled = true;
            continue;
        }
        if matches!(insn.op, Op::Lsl | Op::Asl) && is_dreg(insn.dst.as_ref(), reg) {
            let count = immediate_count(insn);
            if 0 < count && count <= 4 {
                factor *= 1 << count;
                scaled = true;
                continue;
            }
        }
        if insn.op == Op::Mulu && is_dreg(insn.dst.as_ref(), reg) {
            let count = immediate_count(insn);
            if 1 < count && count <= 8 {
                factor *= count;
                scaled = true;
                continue;
            }
        }
        if writes_dreg(insn, reg) {
            return (factor, scaled);
        }
    }
    (factor, scaled)
}

/// Finds the last instruction of `before` that writes register `reg` of
/// `mode` (`Mode::Areg` or `Mode::Dreg`), stopping at a control-flow barrier.
///
/// Returns its index in `before` and the instruction, or `None`.
pub fn definition<'a>(before: &[&'a Insn], mode: Mode, reg: u8) -> Option<(usize, &'a Insn)> {
    for index in (0..before.len()).rev() {
        let insn = before[index];
        if BARRIERS.contains(&insn.flow) {
            return None;
        }
        if mode == Mode::Areg && writes_areg(insn, reg) {
            return Some((index, insn));
        }
        if mode == Mode::Dreg && writes_dreg(insn, reg) {
            return Some((index, insn));
        }
    }
    None
}

/// Finds the entry count implied by a `cmpi #n,dReg` guarding the index
/// register `reg`, looking back past scaling instructions only.
///
/// Returns `n + 1` when it lies in `1..=MAX_ENTRIES`, otherwise `None`.
pub fn compare_bound(before: &[&Insn], reg: u8) -> Option<i64> {
    for insn in before.iter().rev() {
        if BARRIERS.contains(&insn.flow) {
            return None;
        }
        if insn.op == Op::Add && is_dreg(insn.src.as_ref(), reg) && is_dreg(insn.dst.as_ref(), reg)
        {
            continue;
        }
        if matches!(insn.op, Op::Lsl | Op::Asl) && is_dreg(insn.dst.as_ref(), reg) {
            continue;
        }
        if insn.op == Op::Cmpi
            && is_dreg(insn.dst.as_ref(), reg)
            && let Some(src) = insn.src.as_ref().filter(|src| src.mode == Mode::Imm)
        {
            let bound = src.value as i64 + 1;
            if (1..=MAX_ENTRIES).contains(&bound) {
                return Some(bound);
            }
        }
        if writes_dreg(insn, reg) {
            return None;
        }
    }
    None
}

fn lea_base(analysis: &Analysis, before: &[&Insn], end: usize, reg: u8) -> Option<i64> {
    let (_, definition) = definition(&before[..end.min(before.len())], Mode::Areg, reg)?;
    if definition.op != Op::Lea {
        return None;
    }
    let src = definition.src.as_ref()?;
    if !matches!(src.mode, Mode::Pcdisp | Mode::Absw | Mode::Absl) {
        return None;
    }
    let base = src.value as i64 & 0xFF_FFFF;
    analysis.image.contains(base).then_some(base)
}

type Scanned = (Vec<i64>, String);

fn scan_branch_table(
    analysis: &Analysis,
    checker: &mut Checker,
    base: i64,
    stride: i64,
    cap: Option<i64>,
) -> Scanned {
    if ![2, 4, 6, 8].contains(&stride) {
        return (Vec::new(), "unsupported stride".to_string());
    }
    let mut targets = Vec::new();
    let limit = cap.unwrap_or(MAX_ENTRIES);
    let mut position = base;
    let mut bound = format!("first entry that is not a {stride}-byte branch");
    while (targets.len() as i64) < limit {
        if !analysis.image.contains_range(position, stride) {
            bound = "end of image".to_string();
            break;
        }
        if !analysis.instruction_starts.contains(&position)
            && checker.entry_problem(position, stride)
        {
            bound = "known code".to_string();
            break;
        }
        if let Some(problem) = entry_problem(analysis, checker, position, stride, false) {
            bound = problem.to_string();
            break;
        }
        targets.push(position);
        position += stride;
    }
    if cap.is_some_and(|cap| targets.len() as i64 >= cap) {
        bound = "compare bound".to_string();
    }
    (targets, bound)
}

fn entry_problem(
    analysis: &Analysis,
    checker: &mut Checker,
    position: i64,
    stride: i64,
    relaxed: bool,
) -> Option<&'static str> {
    let mut consumed = 0;
    while consumed < stride {
        let insn = analysis.insn_at(position + consumed);
        if insn.flow == Flow::Illegal {
            return Some("illegal inside entry");
        }
        if ENTRY_FLOWS.contains(&insn.flow) {
            if matches!(insn.flow, Flow::Jump | Flow::Cond) {
                let target = insn.target.expect("a branch has a target");
                if !checker.plausible_target(target & 0xFF_FFFF) {
                    return Some("implausible branch target");
                }
            }
            if consumed + insn.length as i64 != stride {
                return Some("entry runs past its slot");
            }
            return None;
        }
        if !relaxed {
            return Some("entry is not a branch");
        }
        consumed += insn.length as i64;
        if consumed > stride {
            return Some("entry runs past its slot");
        }
    }
    None
}

fn scan_offset_table(
    analysis: &Analysis,
    checker: &mut Checker,
    base: i64,
    signed: bool,
    cap: Option<i64>,
) -> Scanned {
    let mut targets = Vec::new();
    let limit = cap.unwrap_or(MAX_ENTRIES);
    let mut position = base;
    let mut lowest: Option<i64> = None;
    let mut bound = "first implausible offset";
    while (targets.len() as i64) < limit {
        if lowest.is_some_and(|lowest| position >= lowest) {
            bound = "lowest target";
            break;
        }
        if analysis.instruction_starts.contains(&position) || checker.entry_problem(position, 2) {
            bound = "known code";
            break;
        }
        let Some(word) = analysis.image.read_word(position) else {
            bound = "end of image";
            break;
        };
        let offset = if signed {
            signed_word(word as i64)
        } else {
            word as i64
        };
        let target = (base + offset) & 0xFF_FFFF;
        if !checker.plausible_target(target) {
            bound = "implausible target";
            break;
        }
        if checker.entry_problem(target, 2) {
            bound = "target splits known code";
            break;
        }
        targets.push(target);
        lowest = Some(lowest.map_or(target, |lowest| lowest.min(target)));
        position += 2;
    }
    if cap.is_some_and(|cap| targets.len() as i64 >= cap) {
        bound = "compare bound";
    }
    (targets, bound.to_string())
}

fn scan_long_table(
    analysis: &Analysis,
    checker: &mut Checker,
    base: i64,
    cap: Option<i64>,
) -> Scanned {
    let mut targets = Vec::new();
    let limit = cap.unwrap_or(MAX_ENTRIES);
    let mut position = base;
    let mut bound = "first implausible address";
    while (targets.len() as i64) < limit {
        if analysis.instruction_starts.contains(&position) || checker.entry_problem(position, 4) {
            bound = "known code";
            break;
        }
        let Some(value) = analysis.image.read_long(position) else {
            bound = "end of image";
            break;
        };
        let target = value as i64 & 0xFF_FFFF;
        if !checker.plausible_target(target) {
            bound = "implausible target";
            break;
        }
        if checker.entry_problem(target, 2) {
            bound = "target splits known code";
            break;
        }
        targets.push(target);
        position += 4;
    }
    if cap.is_some_and(|cap| targets.len() as i64 >= cap) {
        bound = "compare bound";
    }
    (targets, bound.to_string())
}

fn loaded_from_word_table(before: &[&Insn], reg: u8, base: i64) -> bool {
    let Some((_, definition)) = definition(before, Mode::Dreg, reg) else {
        return false;
    };
    if definition.op != Op::Move || definition.size != 2 {
        return false;
    }
    definition
        .src
        .as_ref()
        .is_some_and(|src| src.mode == Mode::Pcindex && (src.value as i64 & 0xFF_FFFF) == base)
}

fn trailing_target(
    analysis: &Analysis,
    checker: &mut Checker,
    base: i64,
    stride: i64,
    targets: &[i64],
) -> bool {
    let end = base + targets.len() as i64 * stride;
    let following = end + stride;
    if !analysis.is_entry(end) {
        return false;
    }
    if entry_problem(analysis, checker, end, stride, true).is_some() {
        return false;
    }
    if analysis.is_entry(following)
        && entry_problem(analysis, checker, following, stride, true).is_none()
    {
        return false;
    }
    true
}

type Classified = (Option<Table>, Idiom);

fn pcindex_table(
    analysis: &Analysis,
    checker: &mut Checker,
    insn: &Insn,
    before: &[&Insn],
) -> Classified {
    let src = insn.src.as_ref().expect("a pcindex site has a source");
    let base = src.value as i64 & 0xFF_FFFF;
    let reg = src.xreg;
    if src.xareg || !analysis.image.contains(base) {
        return (None, Idiom::UntracedRegister);
    }
    if loaded_from_word_table(before, reg, base) {
        let cap = compare_bound(before, reg);
        let (targets, bound) = scan_offset_table(analysis, checker, base, false, cap);
        if !targets.is_empty() {
            return (
                Some(recovered(
                    base,
                    (TableKind::Offset, Idiom::OffsetTable, 2),
                    targets,
                    bound,
                )),
                Idiom::OffsetTable,
            );
        }
        return (None, Idiom::Unrecovered);
    }
    let (scale, known) = infer_scale(before, reg, None);
    let cap = compare_bound(before, reg);
    let candidates: Vec<i64> = if known && [2, 4, 6, 8].contains(&scale) {
        vec![scale]
    } else {
        ENTRY_STRIDES.to_vec()
    };
    for stride in candidates {
        let (mut targets, mut bound) = scan_branch_table(analysis, checker, base, stride, cap);
        if !targets.is_empty() {
            if trailing_target(analysis, checker, base, stride, &targets) {
                targets.push(base + targets.len() as i64 * stride);
                bound = "trailing code entry".to_string();
            }
            return (
                Some(recovered(
                    base,
                    (TableKind::Branch, Idiom::BranchTable, stride),
                    targets,
                    bound,
                )),
                Idiom::BranchTable,
            );
        }
    }
    (None, Idiom::Unrecovered)
}

fn register_table(
    analysis: &Analysis,
    checker: &mut Checker,
    insn: &Insn,
    before: &[&Insn],
) -> Classified {
    let src = insn.src.as_ref().expect("an ind site has a source");
    if src.mode != Mode::Ind {
        return (None, Idiom::UntracedRegister);
    }
    let Some((index, definition)) = definition(before, Mode::Areg, src.reg) else {
        return (None, Idiom::UntracedRegister);
    };
    if definition.op == Op::Movea {
        let Some(table) = definition.src.as_ref().filter(|ea| ea.mode == Mode::Index) else {
            return (None, Idiom::UntracedRegister);
        };
        let Some(base) = lea_base(analysis, before, index, table.reg) else {
            return (None, Idiom::UntracedRegister);
        };
        let cap = compare_bound(&before[..index], table.xreg);
        let (targets, bound) = scan_long_table(analysis, checker, base, cap);
        if !targets.is_empty() {
            return (
                Some(recovered(
                    base,
                    (TableKind::Long, Idiom::LongTable, 4),
                    targets,
                    bound,
                )),
                Idiom::LongTable,
            );
        }
        return (None, Idiom::UntracedRegister);
    }
    if definition.op == Op::Adda {
        let Some(offset) = definition.src.as_ref() else {
            return (None, Idiom::UntracedRegister);
        };
        if offset.mode == Mode::Index {
            let Some(base) = lea_base(analysis, before, index, offset.reg) else {
                return (None, Idiom::UntracedRegister);
            };
            let (stride, _) = infer_scale(before, offset.xreg, Some(index));
            let cap = compare_bound(&before[..index], offset.xreg);
            let (targets, bound) = scan_offset_table(analysis, checker, base, true, cap);
            if !targets.is_empty() {
                return (
                    Some(recovered(
                        base,
                        (TableKind::Offset, Idiom::OffsetTable, stride),
                        targets,
                        bound,
                    )),
                    Idiom::OffsetTable,
                );
            }
            return (None, Idiom::UntracedRegister);
        }
        if offset.mode == Mode::Dreg {
            let load = definition_of_load(&before[..index], offset.reg);
            let Some((load_index, load_src)) = load else {
                return (None, Idiom::Unrecovered);
            };
            let Some(base) = lea_base(analysis, before, load_index, load_src.reg) else {
                return (None, Idiom::Unrecovered);
            };
            let (stride, _) = infer_scale(before, load_src.xreg, Some(load_index));
            let cap = compare_bound(&before[..load_index], load_src.xreg);
            let (targets, bound) = scan_offset_table(analysis, checker, base, false, cap);
            if !targets.is_empty() {
                return (
                    Some(recovered(
                        base,
                        (TableKind::Offset, Idiom::OffsetTable, stride),
                        targets,
                        bound,
                    )),
                    Idiom::OffsetTable,
                );
            }
            return (None, Idiom::Unrecovered);
        }
        return (None, Idiom::Unrecovered);
    }
    (None, Idiom::UntracedRegister)
}

fn definition_of_load<'a>(before: &[&'a Insn], reg: u8) -> Option<(usize, &'a EA)> {
    let (index, load) = definition(before, Mode::Dreg, reg)?;
    if load.op != Op::Move || load.size != 2 {
        return None;
    }
    let src = load.src.as_ref()?;
    (src.mode == Mode::Index).then_some((index, src))
}

fn classify(
    analysis: &Analysis,
    checker: &mut Checker,
    insn: &Insn,
    before: &[&Insn],
) -> Classified {
    match insn.src.as_ref().map(|src| src.mode) {
        Some(Mode::Pcindex) => pcindex_table(analysis, checker, insn, before),
        Some(Mode::Ind) => register_table(analysis, checker, insn, before),
        _ => (None, Idiom::Unrecovered),
    }
}

fn collect_sites(analysis: &Analysis) -> BTreeMap<i64, (usize, usize)> {
    let mut sites: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
    for (function_position, function) in analysis.functions.values().enumerate() {
        let addresses: Vec<&i64> = function.insns.sorted_keys().collect();
        for (index, addr) in addresses.into_iter().enumerate() {
            let insn = function.insns.get(addr).expect("a key of the map");
            if !matches!(insn.flow, Flow::Jumpind | Flow::Callind) {
                continue;
            }
            let replace = match sites.get(addr) {
                None => true,
                Some(&(_, previous)) => index > previous,
            };
            if replace {
                sites.insert(*addr, (function_position, index));
            }
        }
    }
    sites
}

/// The class of every indirect site, in address order.
pub type Classes = IndexMap<i64, Idiom>;

/// Recovers the table behind every indirect jump and call of `analysis`'s
/// functions.
///
/// Returns the recovered tables and the class of every site, both keyed by
/// site address in ascending order. A site in several functions is classified
/// from the function where it has the most instructions before it.
pub fn scan(analysis: &Analysis) -> (IndexMap<i64, Table>, Classes) {
    let mut checker = Checker {
        analysis,
        targets: HashMap::new(),
    };
    let mut tables = IndexMap::new();
    let mut classes = IndexMap::new();
    let mut sorted_bodies: HashMap<usize, Vec<&Insn>> = HashMap::new();
    for (site, (function_position, index)) in collect_sites(analysis) {
        let body = sorted_bodies.entry(function_position).or_insert_with(|| {
            let (_, function) = analysis
                .functions
                .get_index(function_position)
                .expect("a function position");
            function.insns.sorted_iter().map(|(_, insn)| insn).collect()
        });
        let before = &body[..index];
        let insn = body[index];
        let (table, code) = classify(analysis, &mut checker, insn, before);
        classes.insert(site, code);
        if let Some(mut table) = table {
            table.site = site;
            tables.insert(site, table);
        }
    }
    (tables, classes)
}

#[cfg(test)]
mod tests {
    use m68k_core::decode;

    use super::*;
    use crate::test_support::*;

    fn linear(code: &[u8]) -> Vec<Insn> {
        let mut found = Vec::new();
        let mut addr = 0;
        while (addr as usize) < code.len() {
            let insn = decode(code, addr);
            addr += insn.length as i64;
            found.push(insn);
        }
        found
    }

    fn recovered_at(chunks: &[(usize, Vec<u8>)], site: i64) -> (Analysis, Table) {
        let analysis = analyze_plain(build(chunks));
        let table = analysis
            .jump_tables
            .get(&site)
            .expect("the site has a table")
            .clone();
        (analysis, table)
    }

    #[test]
    fn table_kind_and_idiom_spell_as_the_python() {
        // Arrange
        let kinds = [
            TableKind::Offset,
            TableKind::Branch,
            TableKind::Long,
            TableKind::Walk,
            TableKind::Range,
            TableKind::Const,
        ];
        let idioms = [
            Idiom::OffsetTable,
            Idiom::BranchTable,
            Idiom::LongTable,
            Idiom::UntracedRegister,
            Idiom::Unrecovered,
            Idiom::Db,
        ];

        // Act
        let kind_names: Vec<&str> = kinds.iter().map(|kind| kind.as_str()).collect();
        let codes: Vec<&str> = idioms.iter().map(|idiom| idiom.code()).collect();

        // Assert
        assert_eq!(
            kind_names,
            ["offset", "branch", "long", "walk", "range", "const"]
        );
        assert_eq!(codes, ["a", "b", "c", "d", "e", "db"]);
    }

    #[test]
    fn table_to_json_keeps_the_python_key_order() {
        // Arrange
        let table = Table {
            site: 1,
            base: 2,
            kind: TableKind::Branch,
            idiom: Idiom::BranchTable,
            stride: 4,
            targets: vec![2, 6],
            bound: "end of image".to_string(),
        };

        // Act
        let text = table.to_json().dumps();

        // Assert
        assert_eq!(
            text,
            "{\"site\":1,\"base\":2,\"kind\":\"branch\",\"idiom\":\"b\",\
             \"stride\":4,\"targets\":[2,6],\"bound\":\"end of image\"}"
        );
    }

    #[test]
    fn recovered_leaves_the_site_to_the_caller() {
        // Arrange
        let shape = (TableKind::Long, Idiom::LongTable, 4);

        // Act
        let table = recovered(0x300, shape, vec![0x400], "known code".to_string());

        // Assert
        assert_eq!((table.site, table.base, table.stride), (0, 0x300, 4));
    }

    #[test]
    fn signed_word_sign_extends_bit_fifteen() {
        // Arrange
        let words = [0x0000, 0x7FFF, 0x8000, 0xFFFF];

        // Act
        let values: Vec<i64> = words.iter().map(|&word| signed_word(word)).collect();

        // Assert
        assert_eq!(values, [0, 0x7FFF, -0x8000, -1]);
    }

    #[test]
    fn register_writes_are_recognised() {
        // Arrange
        let code = concat(&[&MOVEQ_D0, &lea_a1(0x300), &[0x4C, 0xDF, 0x00, 0x06]]);
        let insns = linear(&code);

        // Act
        let moveq = (writes_dreg(&insns[0], 0), writes_dreg(&insns[0], 1));
        let lea = (writes_areg(&insns[1], 1), writes_areg(&insns[1], 0));
        let movem = (writes_dreg(&insns[2], 1), writes_dreg(&insns[2], 0));

        // Assert
        assert_eq!(moveq, (true, false));
        assert_eq!(lea, (true, false));
        assert_eq!(movem, (true, false));
        assert!(is_dreg(insns[0].dst.as_ref(), 0));
        assert!(!is_dreg(None, 0));
    }

    #[test]
    fn infer_scale_multiplies_doublings_and_shifts() {
        // Arrange
        let doubled = linear(&dispatch_x4());
        let shifted = linear(&concat(&[&MOVEQ_D0, &LSL_W_1_D0]));
        let barrier = linear(&concat(&[&RTS, &ADD_W_D0]));
        let doubled: Vec<&Insn> = doubled.iter().collect();
        let shifted: Vec<&Insn> = shifted.iter().collect();
        let barrier: Vec<&Insn> = barrier.iter().collect();

        // Act
        let full = infer_scale(&doubled, 0, None);
        let cut = infer_scale(&doubled, 0, Some(3));
        let shift = infer_scale(&shifted, 0, None);
        let stopped = infer_scale(&barrier, 0, None);

        // Assert
        assert_eq!(full, (4, true));
        assert_eq!(cut, (2, true));
        assert_eq!(shift, (2, true));
        assert_eq!(stopped, (2, false));
    }

    #[test]
    fn definition_finds_the_last_writer_before_a_barrier() {
        // Arrange
        let code = linear(&concat(&[&lea_a1(0x300), &MOVEQ_D0, &ADD_W_D0]));
        let before: Vec<&Insn> = code.iter().collect();
        let blocked = linear(&concat(&[&MOVEQ_D0, &RTS, &ADD_W_D0]));
        let blocked: Vec<&Insn> = blocked.iter().collect();

        // Act
        let areg = definition(&before, Mode::Areg, 1).map(|(index, _)| index);
        let dreg = definition(&before, Mode::Dreg, 0).map(|(index, _)| index);
        let none = definition(&blocked[..2], Mode::Dreg, 0);

        // Assert
        assert_eq!(areg, Some(0));
        assert_eq!(dreg, Some(2));
        assert!(none.is_none());
    }

    #[test]
    fn compare_bound_reads_cmpi_past_scaling() {
        // Arrange
        let code = linear(&concat(&[&[0x0C, 0x40, 0x00, 0x02], &ADD_W_D0, &ADD_W_D0]));
        let before: Vec<&Insn> = code.iter().collect();
        let unbounded = linear(&concat(&[&MOVEQ_D0, &ADD_W_D0]));
        let unbounded: Vec<&Insn> = unbounded.iter().collect();

        // Act
        let bound = compare_bound(&before, 0);
        let other_register = compare_bound(&before, 1);
        let none = compare_bound(&unbounded, 0);

        // Assert
        assert_eq!(bound, Some(3));
        assert_eq!(other_register, None);
        assert_eq!(none, None);
    }

    #[test]
    fn signed_offset_table_ends_at_the_lowest_target() {
        // Arrange
        let code = concat(&[
            &lea_a1(0x300),
            &MOVEQ_D0,
            &MOVE_B_A0_D0,
            &ADD_W_D0,
            &ADDA_W_INDEX_A1,
            &JMP_A1,
        ]);
        let table = vec![0x00, 0x08, 0x00, 0x10, 0x00, 0x10, 0x00, 0x10];

        // Act
        let (analysis, recovered) = recovered_at(
            &[
                (0x200, code),
                (0x300, table),
                (0x308, RTS.to_vec()),
                (0x310, RTS.to_vec()),
            ],
            0x210,
        );

        // Assert
        assert_eq!(recovered.idiom, Idiom::OffsetTable);
        assert_eq!(recovered.base, 0x300);
        assert_eq!(recovered.targets, [0x308, 0x310, 0x310, 0x310]);
        assert_eq!(recovered.bound, "lowest target");
        assert!(analysis.functions.contains_key(&0x308));
        assert_eq!(
            analysis.indirect_classes.get(&0x210),
            Some(&Idiom::OffsetTable)
        );
    }

    #[test]
    fn unsigned_offset_table_through_a_data_register() {
        // Arrange
        let code = concat(&[
            &lea_a1(0x300),
            &MOVEQ_D0,
            &MOVE_B_A0_D0,
            &ADD_W_D0,
            &MOVE_W_INDEX_D0,
            &ADDA_L_D0_A1,
            &JMP_A1,
        ]);
        let table = vec![0x00, 0x08, 0x00, 0x18, 0x00, 0x18];

        // Act
        let (_, recovered) = recovered_at(
            &[
                (0x200, code),
                (0x300, table),
                (0x308, RTS.to_vec()),
                (0x318, RTS.to_vec()),
            ],
            0x212,
        );

        // Assert
        assert_eq!(recovered.kind, TableKind::Offset);
        assert_eq!(recovered.targets, [0x308, 0x318, 0x318]);
    }

    #[test]
    fn word_table_read_by_a_pcindex_jump() {
        // Arrange
        let code = vec![0x32, 0x3B, 0x10, 0x06, 0x4E, 0xFB, 0x10, 0x02];
        let table = vec![0x00, 0x08, 0x00, 0x0C, 0x00, 0x0C, 0x00, 0x0C];

        // Act
        let (_, recovered) = recovered_at(
            &[
                (0x200, code),
                (0x208, table),
                (0x210, RTS.to_vec()),
                (0x214, RTS.to_vec()),
            ],
            0x204,
        );

        // Assert
        assert_eq!(recovered.idiom, Idiom::OffsetTable);
        assert_eq!(recovered.base, 0x208);
        assert_eq!(recovered.targets, [0x210, 0x214, 0x214, 0x214]);
    }

    #[test]
    fn branch_table_scaled_by_four() {
        // Arrange
        let code = concat(&[&dispatch_x4(), &pc_jump(0x208, 0x20C)]);
        let table = concat(&[&bra_w(0x20C, 0x240), &bra_w(0x210, 0x250), &NOP]);

        // Act
        let (analysis, recovered) = recovered_at(
            &[
                (0x200, code),
                (0x20C, table),
                (0x240, RTS.to_vec()),
                (0x250, RTS.to_vec()),
            ],
            0x208,
        );

        // Assert
        assert_eq!(recovered.idiom, Idiom::BranchTable);
        assert_eq!(recovered.stride, 4);
        assert_eq!(recovered.targets, [0x20C, 0x210]);
        let function = analysis.functions.get(&0x20C).expect("a table target");
        assert!(function.insns.contains_key(&0x240));
    }

    #[test]
    fn branch_table_of_words_scaled_by_two() {
        // Arrange
        let code = concat(&[&dispatch_x4()[..4], &LSL_W_1_D0, &pc_jump(0x206, 0x20A)]);
        let table = concat(&[&RTS, &bra_s_to(0x20C, 0x230), &bra_s_to(0x20E, 0x230), &NOP]);

        // Act
        let (_, recovered) = recovered_at(
            &[(0x200, code), (0x20A, table), (0x230, RTS.to_vec())],
            0x206,
        );

        // Assert
        assert_eq!(recovered.stride, 2);
        assert_eq!(recovered.targets, [0x20A, 0x20C, 0x20E]);
    }

    #[test]
    fn long_address_table_ends_at_an_odd_address() {
        // Arrange
        let code = concat(&[&lea_a1(0x300), &MOVEA_INDEX_A1, &JSR_A1]);
        let table = concat(&[&long(0x400), &long(0x500), &long(0x600), &long(0x50001)]);
        let rts = RTS.to_vec();

        // Act
        let (analysis, recovered) = recovered_at(
            &[
                (0x200, code),
                (0x300, table),
                (0x400, rts.clone()),
                (0x500, rts.clone()),
                (0x600, rts),
            ],
            0x20A,
        );

        // Assert
        assert_eq!(recovered.idiom, Idiom::LongTable);
        assert_eq!(recovered.targets, [0x400, 0x500, 0x600]);
        let caller = analysis.functions.get(&0x200).expect("the reset entry");
        assert_eq!(caller.calls, [0x400, 0x500, 0x600]);
    }

    #[test]
    fn compare_bound_caps_a_branch_table() {
        // Arrange
        let code = concat(&[
            &[0x0C, 0x40, 0x00, 0x02, 0x62, 0x1A],
            &ADD_W_D0,
            &ADD_W_D0,
            &pc_jump(0x20A, 0x20E),
        ]);
        let table = concat(&[
            &bra_w(0x20E, 0x240),
            &bra_w(0x212, 0x240),
            &bra_w(0x216, 0x240),
            &bra_w(0x21A, 0x240),
        ]);

        // Act
        let (_, recovered) = recovered_at(
            &[
                (0x200, code),
                (0x20E, table),
                (0x220, RTS.to_vec()),
                (0x240, RTS.to_vec()),
            ],
            0x20A,
        );

        // Assert
        assert_eq!(recovered.targets.len(), 3);
        assert_eq!(recovered.bound, "compare bound");
    }

    #[test]
    fn implausible_entry_ends_a_table() {
        // Arrange
        let code = concat(&[&dispatch_x4(), &pc_jump(0x208, 0x20C)]);
        let table = concat(&[
            &bra_w(0x20C, 0x240),
            &bra_w(0x210, 0x240),
            &bra_w(0x214, 0x2000),
        ]);

        // Act
        let (_, recovered) = recovered_at(
            &[(0x200, code), (0x20C, table), (0x240, RTS.to_vec())],
            0x208,
        );

        // Assert
        assert_eq!(recovered.targets, [0x20C, 0x210]);
        assert_eq!(recovered.bound, "implausible branch target");
    }

    #[test]
    fn scan_classifies_an_unknown_register_jump() {
        // Arrange
        let analysis = analyze_plain(build(&[(0x200, JMP_A0.to_vec())]));

        // Act
        let (tables, classes) = scan(&analysis);

        // Assert
        assert!(tables.is_empty());
        assert_eq!(classes.get(&0x200), Some(&Idiom::UntracedRegister));
    }

    #[test]
    fn nested_tables_reach_a_fixed_point() {
        // Arrange
        let outer = concat(&[&dispatch_x4(), &pc_jump(0x208, 0x20C)]);
        let inner = concat(&[&dispatch_x4(), &pc_jump(0x308, 0x30C)]);
        let chunks = [
            (0x200, outer),
            (
                0x20C,
                concat(&[&bra_w(0x20C, 0x240), &bra_w(0x210, 0x300), &NOP]),
            ),
            (0x240, RTS.to_vec()),
            (0x300, inner),
            (0x30C, concat(&[&bra_w(0x30C, 0x380), &NOP])),
            (0x380, RTS.to_vec()),
        ];

        // Act
        let analysis = analyze_plain(build(&chunks));

        // Assert
        let targets = |site: i64| {
            analysis
                .jump_tables
                .get(&site)
                .map(|table| table.targets.clone())
        };
        assert_eq!(targets(0x208), Some(vec![0x20C, 0x210]));
        assert_eq!(targets(0x308), Some(vec![0x30C]));
    }
}
