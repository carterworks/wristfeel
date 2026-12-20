//! Static walk of the game's object-script interpreter, a port of
//! `tools/m68k/objscript.py`.
//!
//! The interpreter dispatches each script opcode through a table of `bra.w`
//! handlers; each handler reads its operands through `a2` and either resumes
//! the dispatch loop (`next`), yields to the next frame, or does something
//! the walk cannot follow (`unknown`). Running every handler symbolically
//! gives each opcode's length and the routine addresses it calls or stores,
//! which a walk over every reachable script turns into target sets.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use m68k_core::{EA, Flow, Image, Mode, Op, decode, mask};

use crate::error::{Error, ErrorKind};
use crate::indirect_db::{Root, RootKind};
use crate::ordered::IndexMap;
use crate::python::hex02;

/// The address register that points into the script (`a2`).
pub const SCRIPT_REG: u8 = 2;
/// The most instructions one path through a handler may run.
pub const MAX_HANDLER_STEPS: usize = 64;
/// The most script opcodes one walk visits.
pub const MAX_SCRIPT_OPS: usize = 20000;

/// A script address relative to the opcode being run: the opcode address plus
/// `constant` plus the signed words read at each of `terms` (offsets from the
/// opcode address).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Addr {
    /// Bytes added to the opcode address.
    pub constant: i64,
    /// Offsets of script words whose signed values are added too.
    pub terms: Vec<i64>,
}

impl Addr {
    /// `constant` bytes past the opcode address, with no word terms.
    pub fn new(constant: i64) -> Addr {
        Addr {
            constant,
            terms: Vec::new(),
        }
    }

    /// This address moved by `constant` bytes and by the words at `terms`.
    pub fn plus(&self, constant: i64, terms: &[i64]) -> Addr {
        let mut all = self.terms.clone();
        all.extend_from_slice(terms);
        Addr {
            constant: self.constant + constant,
            terms: all,
        }
    }

    /// The absolute address for the opcode at `opcode_addr`, masked to 24 bits.
    ///
    /// # Errors
    ///
    /// The Python's `TypeError` when a term's word lies outside `image`.
    pub fn at(&self, image: &Image, opcode_addr: i64) -> Result<i64, Error> {
        let mut value = opcode_addr + self.constant;
        for &offset in &self.terms {
            value += signed_word(image, opcode_addr + offset)?;
        }
        Ok(mask(value) as i64)
    }
}

/// A branch condition on a script byte: (offset of the byte from the opcode,
/// 68000 condition code, whether the branch was taken). Only `bpl` (10) and
/// `bmi` (11) are evaluated; others always hold.
pub type Cond = (i64, u8, bool);

/// How a path through a handler ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EndKind {
    /// Back to the dispatch loop: the next opcode is at the path's `a2`.
    Next,
    /// Returns to another frame through a pushed address.
    Yield,
    /// Anything the walk cannot follow.
    Unknown,
}

impl EndKind {
    /// The Python spelling: `next`, `yield` or `unknown`.
    pub fn as_str(self) -> &'static str {
        match self {
            EndKind::Next => "next",
            EndKind::Yield => "yield",
            EndKind::Unknown => "unknown",
        }
    }
}

/// One end of a path through a handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    /// How the path ends.
    pub kind: EndKind,
    /// Where `a2` points when it ends.
    pub a2: Addr,
    /// The conditions the path took.
    pub conds: Vec<Cond>,
}

/// What symbolically running one handler found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Handler {
    /// Every path's end.
    pub ends: Vec<End>,
    /// `jsr (a2)` calls: the call site, where `a2` points, and the path's conditions.
    pub calls: Vec<(i64, Addr, Vec<Cond>)>,
    /// Routine addresses stored into `(disp,a0)`: the displacement, the
    /// address stored, and the path's conditions.
    pub stores: Vec<(i32, Addr, Vec<Cond>)>,
}

fn signed_word(image: &Image, addr: i64) -> Result<i64, Error> {
    let word = image
        .read_word(addr)
        .ok_or_else(|| Error::none_operand('&', true))? as i64;
    Ok(if word & 0x8000 != 0 {
        word - 0x10000
    } else {
        word
    })
}

fn is_a2(operand: Option<&EA>, mode: Mode) -> bool {
    operand.is_some_and(|ea| ea.mode == mode && ea.reg == SCRIPT_REG)
}

fn dreg(operand: Option<&EA>) -> Option<u8> {
    operand.filter(|ea| ea.mode == Mode::Dreg).map(|ea| ea.reg)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    Byte(i64),
    Sw(i64),
    Addr(Addr),
}

#[derive(Clone, Default)]
struct Regs {
    registers: BTreeMap<u8, Option<Value>>,
    test: Option<Option<i64>>,
}

impl Regs {
    fn get(&self, reg: u8) -> Option<&Value> {
        self.registers.get(&reg).and_then(Option::as_ref)
    }

    fn set(&mut self, reg: u8, value: Option<Value>) {
        self.registers.insert(reg, value);
    }

    fn test(&self) -> Option<i64> {
        self.test.flatten()
    }
}

struct Frame {
    addr: i64,
    a2: Addr,
    regs: Regs,
    conds: Vec<Cond>,
    saved: Vec<Addr>,
    steps: usize,
}

/// Runs the handler at `start` symbolically along every path.
///
/// `resume` is the dispatch loop's address after the indirect jump, and
/// `call_sites` the `jsr (a2)` instructions that count as script calls.
pub fn run_handler(image: &Image, start: i64, resume: i64, call_sites: &HashSet<i64>) -> Handler {
    let mut handler = Handler::default();
    let mut stack = vec![Frame {
        addr: start,
        a2: Addr::new(1),
        regs: Regs::default(),
        conds: Vec::new(),
        saved: Vec::new(),
        steps: 0,
    }];
    while let Some(frame) = stack.pop() {
        let Frame {
            mut addr,
            mut a2,
            mut regs,
            mut conds,
            mut saved,
            mut steps,
        } = frame;
        let mut pushed: Option<i64> = None;
        loop {
            steps += 1;
            if steps > MAX_HANDLER_STEPS {
                handler.ends.push(End {
                    kind: EndKind::Unknown,
                    a2,
                    conds,
                });
                break;
            }
            let insn = decode(&image.flat, addr);
            let src = insn.src.as_ref();
            let dst = insn.dst.as_ref();
            let next = addr + insn.length as i64;
            let unknown = |a2: Addr, conds: Vec<Cond>| End {
                kind: EndKind::Unknown,
                a2,
                conds,
            };
            if insn.op == Op::Pea
                && src.is_some_and(|ea| matches!(ea.mode, Mode::Absw | Mode::Absl))
            {
                pushed = Some(mask(src.expect("checked").value as i64) as i64);
                addr = next;
                continue;
            }
            if insn.flow == Flow::Ret {
                let kind = match pushed {
                    Some(address) if address == resume => EndKind::Next,
                    Some(_) => EndKind::Yield,
                    None => EndKind::Unknown,
                };
                handler.ends.push(End { kind, a2, conds });
                break;
            }
            if insn.flow == Flow::Callind {
                if is_a2(src, Mode::Ind) && call_sites.contains(&addr) {
                    handler.calls.push((addr, a2.clone(), conds.clone()));
                }
                regs = Regs::default();
                addr = next;
                continue;
            }
            if insn.flow == Flow::Call {
                regs = Regs::default();
                addr = next;
                continue;
            }
            if insn.flow == Flow::Jump {
                let target = mask(insn.target.expect("a jump has a target")) as i64;
                if target == resume {
                    handler.ends.push(End {
                        kind: EndKind::Next,
                        a2,
                        conds,
                    });
                    break;
                }
                addr = target;
                continue;
            }
            if insn.flow == Flow::Cond {
                let cond = insn.cond.expect("a conditional branch has a condition");
                let (mut taken, mut fall) = (conds.clone(), conds.clone());
                if let Some(test) = regs.test() {
                    taken.push((test, cond, true));
                    fall.push((test, cond, false));
                }
                stack.push(Frame {
                    addr: mask(insn.target.expect("a branch has a target")) as i64,
                    a2: a2.clone(),
                    regs: regs.clone(),
                    conds: taken,
                    saved: saved.clone(),
                    steps,
                });
                conds = fall;
                addr = next;
                continue;
            }
            if insn.flow != Flow::Next {
                handler.ends.push(unknown(a2, conds));
                break;
            }
            regs.test = None;
            if is_a2(src, Mode::Postinc) {
                let size = if insn.op != Op::Movem {
                    insn.size as i64
                } else {
                    insn.size as i64 * insn.extra.regs.as_ref().map_or(0, Vec::len) as i64
                };
                if let Some(reg) = dreg(dst) {
                    let value = if !a2.terms.is_empty() {
                        None
                    } else if insn.size == 1 {
                        Some(Value::Byte(a2.constant))
                    } else if insn.size == 2 {
                        Some(Value::Sw(a2.constant))
                    } else {
                        None
                    };
                    regs.set(reg, value);
                }
                a2 = a2.plus(size, &[]);
                if dst.is_some_and(|ea| ea.mode == Mode::Disp && ea.reg == 0 && ea.disp == 0x10) {
                    handler.ends.push(unknown(a2, conds));
                    break;
                }
                addr = next;
                continue;
            }
            if is_a2(src, Mode::Ind) && dreg(dst).is_some() {
                let value =
                    (insn.size == 2 && a2.terms.is_empty()).then_some(Value::Sw(a2.constant));
                regs.set(dst.expect("checked").reg, value);
                addr = next;
                continue;
            }
            if matches!(insn.op, Op::Adda | Op::Addq | Op::Add | Op::Lea)
                && dst.is_some_and(|ea| ea.mode == Mode::Areg && ea.reg == SCRIPT_REG)
            {
                let src_ea = src.expect("an add or lea has a source");
                if insn.op == Op::Lea && is_a2(src, Mode::Disp) {
                    a2 = a2.plus(src_ea.disp as i64, &[]);
                } else if insn.op == Op::Lea && is_a2(src, Mode::Ind) {
                } else if src_ea.mode == Mode::Imm {
                    a2 = a2.plus(src_ea.value as i64, &[]);
                } else if let Some(Value::Sw(offset)) =
                    dreg(src).and_then(|reg| regs.get(reg)).cloned()
                {
                    a2 = a2.plus(0, &[offset]);
                } else {
                    handler.ends.push(unknown(a2, conds));
                    break;
                }
                addr = next;
                continue;
            }
            let src_mode = src.map(|ea| (ea.mode, ea.reg));
            let dst_mode = dst.map(|ea| (ea.mode, ea.reg));
            if insn.op == Op::Move
                && insn.size == 4
                && src_mode == Some((Mode::Areg, SCRIPT_REG))
                && dst_mode == Some((Mode::Predec, 7))
            {
                saved.push(a2.clone());
                addr = next;
                continue;
            }
            if insn.op == Op::Movea
                && insn.size == 4
                && src_mode == Some((Mode::Postinc, 7))
                && dst.is_some_and(|ea| ea.reg == SCRIPT_REG)
            {
                match saved.pop() {
                    Some(restored) => a2 = restored,
                    None => {
                        handler.ends.push(unknown(a2, conds));
                        break;
                    }
                }
                addr = next;
                continue;
            }
            if insn.op == Op::Add
                && insn.size == 4
                && src_mode == Some((Mode::Areg, SCRIPT_REG))
                && dreg(dst).is_some()
            {
                let reg = dst.expect("checked").reg;
                let value = match regs.get(reg) {
                    Some(Value::Sw(offset)) => Some(Value::Addr(a2.plus(0, &[*offset]))),
                    Some(Value::Byte(_) | Value::Addr(_)) | None => None,
                };
                regs.set(reg, value);
                addr = next;
                continue;
            }
            if insn.op == Op::Ext && dreg(dst).is_some() {
                addr = next;
                continue;
            }
            if insn.op == Op::Tst && dreg(dst).is_some() {
                let value = match regs.get(dst.expect("checked").reg) {
                    Some(Value::Byte(constant)) if insn.size == 1 => Some(*constant),
                    Some(Value::Byte(_) | Value::Sw(_) | Value::Addr(_)) | None => None,
                };
                regs.test = Some(value);
                addr = next;
                continue;
            }
            if insn.op == Op::Move
                && insn.size == 4
                && dreg(src).is_some()
                && dst.is_some_and(|ea| ea.mode == Mode::Disp && ea.reg == 0)
            {
                if let Some(Value::Addr(value)) = regs.get(src.expect("checked").reg) {
                    handler
                        .stores
                        .push((dst.expect("checked").disp, value.clone(), conds.clone()));
                }
                addr = next;
                continue;
            }
            if dst.is_some_and(|ea| ea.mode == Mode::Areg && ea.reg == SCRIPT_REG) {
                handler.ends.push(unknown(a2, conds));
                break;
            }
            if dst.is_some_and(|ea| ea.mode == Mode::Disp && ea.reg == 0 && ea.disp == 0x10) {
                handler.ends.push(unknown(a2, conds));
                break;
            }
            if let Some(reg) = dreg(dst)
                && !matches!(insn.op, Op::Cmp | Op::Cmpi | Op::Tst | Op::Btst)
            {
                regs.set(reg, None);
            }
            addr = next;
        }
    }
    handler
}

fn holds(image: &Image, opcode_addr: i64, conds: &[Cond]) -> Result<bool, Error> {
    for &(test, cond, taken) in conds {
        let byte = image
            .read(opcode_addr + test, 1)
            .ok_or_else(|| Error::none_operand('&', true))?;
        let negative = byte & 0x80 != 0;
        let truth = match cond {
            11 => negative,
            10 => !negative,
            _ => continue,
        };
        if truth != taken {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Reads the interpreter whose indirect dispatch is at `site`.
///
/// Returns the dispatch table's address, the resume address after the
/// dispatch, and every handler of the table's leading run of `bra.w`s.
///
/// # Errors
///
/// The Python's `AttributeError` when the instruction at `site` has no source
/// operand.
pub fn interpreter(image: &Image, site: i64) -> Result<(i64, i64, Vec<i64>), Error> {
    let insn = decode(&image.flat, site);
    let Some(src) = insn.src.as_ref() else {
        return Err(Error::new(
            ErrorKind::AttributeError,
            "'NoneType' object has no attribute 'value'",
        ));
    };
    let base = mask(src.value as i64) as i64;
    let resume = site + insn.length as i64;
    let mut handlers = Vec::new();
    let mut slot = base;
    loop {
        let branch = decode(&image.flat, slot);
        if branch.op != Op::Bra || branch.length != 4 {
            break;
        }
        handlers.push(mask(branch.target.expect("a bra has a target")) as i64);
        slot += 4;
    }
    Ok((base, resume, handlers))
}

/// What a walk over every reachable script found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WalkResult {
    /// Sorted targets by role: `call` first, then each `obj:+DISP` in the
    /// order first found.
    pub roles: IndexMap<String, Vec<i64>>,
    /// Number of script starts the roots gave.
    pub scripts: usize,
    /// Number of opcodes visited.
    pub ops: usize,
}

fn block(image: &Image, block: i64) -> Result<Vec<i64>, Error> {
    let count = image
        .read_word(block)
        .ok_or_else(|| Error::none_operand('+', true))? as i64;
    (0..count + 1)
        .map(|index| {
            image
                .read_word(block + 2 + 2 * index)
                .map(|offset| mask(block + offset as i64) as i64)
                .ok_or_else(|| Error::none_operand('+', false))
        })
        .collect()
}

/// Walks every script reachable from `roots` through the interpreter at
/// `site` and collects the call and store targets of the opcodes visited.
///
/// # Errors
///
/// Those of [`interpreter`], and the Python's `TypeError` when a root, block
/// or operand word lies outside `image`.
pub fn walk(image: &Image, site: i64, roots: &[Root]) -> Result<WalkResult, Error> {
    let (_, resume, handlers) = interpreter(image, site)?;
    let mut call_sites = HashSet::new();
    for &start in &handlers {
        let mut addr = start;
        for _ in 0..MAX_HANDLER_STEPS {
            let insn = decode(&image.flat, addr);
            if insn.flow == Flow::Callind && is_a2(insn.src.as_ref(), Mode::Ind) {
                call_sites.insert(addr);
            }
            if matches!(insn.flow, Flow::Ret | Flow::Jump) {
                break;
            }
            addr += insn.length as i64;
        }
    }
    let runs: Vec<Handler> = handlers
        .iter()
        .map(|&start| run_handler(image, start, resume, &call_sites))
        .collect();
    let mut found: IndexMap<String, BTreeSet<i64>> = IndexMap::new();
    found.insert("call".to_string(), BTreeSet::new());
    let mut starts = Vec::new();
    for root in roots {
        match root.kind {
            RootKind::Master => {
                for index in 0..root.count.max(0) {
                    let offset = signed_word(image, root.addr + 2 * index)?;
                    starts.extend(block(image, mask(root.addr + offset) as i64)?);
                }
            }
            RootKind::Block => starts.extend(block(image, root.addr)?),
            RootKind::Start => starts.push(root.addr),
        }
    }
    let mut seen = HashSet::new();
    let mut stack = starts.clone();
    while seen.len() < MAX_SCRIPT_OPS {
        let Some(addr) = stack.pop() else {
            break;
        };
        if seen.contains(&addr) || !image.contains(addr) {
            continue;
        }
        seen.insert(addr);
        let opcode = image.read(addr, 1).expect("the image contains the address");
        if opcode & 0x80 != 0 || !opcode.is_multiple_of(4) || (opcode / 4) as usize >= runs.len() {
            continue;
        }
        let run = &runs[(opcode / 4) as usize];
        for (_, a2, conds) in &run.calls {
            if holds(image, addr, conds)? {
                let target = a2.at(image, addr)?;
                found
                    .get_mut(&"call".to_string())
                    .expect("call is always present")
                    .insert(target);
            }
        }
        for (disp, value, conds) in &run.stores {
            if holds(image, addr, conds)? {
                let target = value.at(image, addr)?;
                found
                    .setdefault(format!("obj:+{}", hex02(*disp as i64)), BTreeSet::new)
                    .insert(target);
            }
        }
        for end in &run.ends {
            if end.kind == EndKind::Next && holds(image, addr, &end.conds)? {
                stack.push(end.a2.at(image, addr)?);
            }
        }
    }
    let roles = found
        .iter()
        .map(|(role, targets)| (role.clone(), targets.iter().copied().collect()))
        .collect();
    Ok(WalkResult {
        roles,
        scripts: starts.len(),
        ops: seen.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    const RESUME: i64 = 0x1004;
    const HANDLERS: [i64; 6] = [0x1040, 0x1050, 0x1060, 0x1070, 0x1080, 0x10A0];

    fn addr(constant: i64, terms: &[i64]) -> Addr {
        Addr {
            constant,
            terms: terms.to_vec(),
        }
    }

    fn handler(start: i64) -> Handler {
        let image = interpreter_image().image;
        run_handler(&image, start, RESUME, &HashSet::from([0x1060]))
    }

    fn root(kind: RootKind, addr: i64, count: i64) -> Root {
        Root { kind, addr, count }
    }

    #[test]
    fn end_kinds_spell_as_the_python() {
        // Arrange
        let kinds = [EndKind::Next, EndKind::Yield, EndKind::Unknown];

        // Act
        let names = kinds.map(EndKind::as_str);

        // Assert
        assert_eq!(names, ["next", "yield", "unknown"]);
    }

    #[test]
    fn addr_adds_constants_and_signed_words() {
        // Arrange
        let image = build(&[(0x300, vec![0xFF, 0xFE, 0x00, 0x10])]);
        let base = Addr::new(1);

        // Act
        let moved = base.plus(3, &[0]).plus(0, &[2]);
        let value = moved.at(&image, 0x300);
        let outside = Addr::new(0).plus(0, &[0]).at(&image, 0x2000);

        // Assert
        assert_eq!(moved, addr(4, &[0, 2]));
        assert_eq!(value, Ok(0x300 + 4 - 2 + 0x10));
        assert_eq!(
            outside.map_err(|error| error.kind),
            Err(ErrorKind::TypeError)
        );
    }

    #[test]
    fn handlers_give_the_python_ends_calls_and_stores() {
        // Arrange
        let starts = HANDLERS;

        // Act
        let runs: Vec<Handler> = starts.iter().map(|&start| handler(start)).collect();

        // Assert
        let ends = |run: &Handler| -> Vec<(EndKind, Addr, Vec<Cond>)> {
            run.ends
                .iter()
                .map(|end| (end.kind, end.a2.clone(), end.conds.clone()))
                .collect()
        };
        assert_eq!(ends(&runs[0]), [(EndKind::Next, addr(1, &[]), vec![])]);
        assert_eq!(ends(&runs[1]), [(EndKind::Next, addr(2, &[]), vec![])]);
        assert_eq!(ends(&runs[2]), [(EndKind::Unknown, addr(1, &[]), vec![])]);
        assert_eq!(runs[2].calls, [(0x1060, addr(1, &[]), vec![])]);
        assert_eq!(ends(&runs[3]), [(EndKind::Next, addr(1, &[1]), vec![])]);
        assert_eq!(ends(&runs[4]), [(EndKind::Next, addr(3, &[]), vec![])]);
        assert_eq!(runs[4].stores, [(0x24, addr(1, &[1]), vec![])]);
        assert_eq!(
            ends(&runs[5]),
            [
                (EndKind::Next, addr(2, &[]), vec![(1, 11, false)]),
                (EndKind::Unknown, addr(2, &[]), vec![(1, 11, true)]),
            ]
        );
    }

    #[test]
    fn interpreter_reads_the_dispatch_table() {
        // Arrange
        let built = interpreter_image();

        // Act
        let found = interpreter(&built.image, built.site);

        // Assert
        assert_eq!(found, Ok((0x1012, RESUME, HANDLERS.to_vec())));
    }

    #[test]
    fn interpreter_without_a_source_operand_is_an_attribute_error() {
        // Arrange
        let image = build(&[(0x200, RTS.to_vec())]);

        // Act
        let error = interpreter(&image, 0x200).expect_err("rts has no source");

        // Assert
        assert_eq!(error.kind, ErrorKind::AttributeError);
        assert_eq!(error.message, "'NoneType' object has no attribute 'value'");
    }

    #[test]
    fn walks_match_the_python_from_every_root_kind() {
        // Arrange
        let built = interpreter_image();
        let roots = [
            vec![root(RootKind::Start, built.scripts, 0)],
            vec![root(RootKind::Block, built.block, 0)],
            vec![root(RootKind::Master, built.master, 1)],
            vec![root(RootKind::Start, built.scripts + 0x30, 0)],
        ];

        // Act
        let results: Vec<WalkResult> = roots
            .iter()
            .map(|roots| walk(&built.image, built.site, roots).expect("a valid walk"))
            .collect();

        // Assert
        let roles = |result: &WalkResult| -> Vec<(String, Vec<i64>)> {
            result
                .roles
                .iter()
                .map(|(role, targets)| (role.clone(), targets.clone()))
                .collect()
        };
        assert_eq!(
            roles(&results[0]),
            [
                ("call".to_string(), vec![4377]),
                ("obj:+24".to_string(), vec![4387])
            ]
        );
        assert_eq!((results[0].scripts, results[0].ops), (1, 5));
        assert_eq!(roles(&results[1]), [("call".to_string(), vec![4641])]);
        assert_eq!((results[1].scripts, results[1].ops), (2, 5));
        assert_eq!(results[2], results[1]);
        assert_eq!(roles(&results[3]), [("call".to_string(), vec![])]);
        assert_eq!((results[3].scripts, results[3].ops), (1, 1));
    }
}
