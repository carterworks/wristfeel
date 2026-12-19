//! Recursive-descent analysis of the Z80 driver image (tools/z80/analysis.py).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use crate::decode::{DecodeError, Insn, decode};
use crate::pycompat::{Uncaught, hex};

/// First address past the driver code when the caller gives no `code_end`.
pub const CODE_END_DEFAULT: i64 = 0x02DC;
/// First byte of the 68000/Z80 mailbox at the top of Z80 RAM.
pub const MAILBOX_START: u16 = 0x1FEA;
/// Last byte of the mailbox.
pub const MAILBOX_END: u16 = 0x1FFF;
/// First YM2612 register port.
pub const YM_START: u16 = 0x4000;
/// Last YM2612 register port.
pub const YM_END: u16 = 0x4003;
/// The 68000 bank register.
pub const BANK_REGISTER: u16 = 0x6000;
/// The PSG port.
pub const PSG_PORT: u16 = 0x7F11;
/// How many (address, state, return stack) triples the walk visits before it
/// gives up.
pub const MAX_STATES: usize = 200000;

/// Why [`analyze`] stopped.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AnalysisError {
    /// The `AnalysisError` analysis.py raises; the message is its text.
    #[error("{0}")]
    Error(String),
    /// An exception analysis.py does not catch (a `KeyError` or `TypeError`).
    #[error(transparent)]
    Uncaught(Uncaught),
}

/// Whether an access reads or writes memory; declared in the order Python
/// sorts the strings "read" and "write".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AccessKind {
    /// The instruction reads the address.
    Read,
    /// The instruction writes the address.
    Write,
}

impl AccessKind {
    /// The Python string for the kind: "read" or "write".
    pub const fn as_str(self) -> &'static str {
        match self {
            AccessKind::Read => "read",
            AccessKind::Write => "write",
        }
    }
}

impl fmt::Display for AccessKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// What an accessed address is, by the ranges of the Z80 memory map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AccessClass {
    /// The address is not a known constant.
    Unknown,
    /// Below `code_end`.
    Code,
    /// Inside the image past `code_end`.
    Data,
    /// The mailbox, [`MAILBOX_START`]..=[`MAILBOX_END`].
    Mailbox,
    /// The YM2612 ports, [`YM_START`]..=[`YM_END`].
    Ym,
    /// [`BANK_REGISTER`].
    Bank,
    /// [`PSG_PORT`].
    Psg,
    /// The banked 68000 window from 0x8000.
    Window,
    /// Any other RAM address.
    Ram,
}

impl AccessClass {
    /// The Python string for the class, such as "mailbox".
    pub const fn as_str(self) -> &'static str {
        match self {
            AccessClass::Unknown => "unknown",
            AccessClass::Code => "code",
            AccessClass::Data => "data",
            AccessClass::Mailbox => "mailbox",
            AccessClass::Ym => "ym",
            AccessClass::Bank => "bank",
            AccessClass::Psg => "psg",
            AccessClass::Window => "window",
            AccessClass::Ram => "ram",
        }
    }
}

impl fmt::Display for AccessClass {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// The direction of a port instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PortDirection {
    /// An `in` instruction.
    In,
    /// An `out` instruction.
    Out,
}

impl PortDirection {
    /// The Python string for the direction: "in" or "out".
    pub const fn as_str(self) -> &'static str {
        match self {
            PortDirection::In => "in",
            PortDirection::Out => "out",
        }
    }
}

impl fmt::Display for PortDirection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// One memory access the walk saw: the `Access` record of analysis.py, field
/// for field.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Access {
    /// Address of the accessing instruction.
    pub site: u16,
    /// Read or write.
    pub kind: AccessKind,
    /// The accessed address when the walk knows it.
    pub addr: Option<u16>,
    /// What the address is.
    pub cls: AccessClass,
    /// Disassembly of the accessing instruction.
    pub text: String,
}

/// The analysis's `insns` dict: keyed by the address the walk fetched at,
/// iterated in insertion order as the Python dict is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsnMap {
    entries: Vec<(i64, Insn)>,
    index: HashMap<i64, usize>,
}

impl InsnMap {
    /// An empty map.
    pub fn new() -> InsnMap {
        InsnMap::default()
    }

    /// Stores `insn` under `addr`; an existing key keeps its place in the
    /// order, as a Python dict assignment does.
    pub fn insert(&mut self, addr: i64, insn: Insn) {
        match self.index.get(&addr) {
            Some(&position) => self.entries[position].1 = insn,
            None => {
                self.index.insert(addr, self.entries.len());
                self.entries.push((addr, insn));
            }
        }
    }

    /// The instruction stored under `addr`, if any.
    pub fn get(&self, addr: i64) -> Option<&Insn> {
        self.index
            .get(&addr)
            .map(|&position| &self.entries[position].1)
    }

    /// Whether `addr` is a key.
    pub fn contains_key(&self, addr: i64) -> bool {
        self.index.contains_key(&addr)
    }

    /// The number of instructions.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the map holds no instruction.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The (address, instruction) pairs in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (i64, &Insn)> {
        self.entries.iter().map(|(addr, insn)| (*addr, insn))
    }

    /// The instructions in insertion order.
    pub fn values(&self) -> impl Iterator<Item = &Insn> {
        self.entries.iter().map(|(_, insn)| insn)
    }

    /// The (address, instruction) pairs in address order, as
    /// `for addr in sorted(insns)` visits them.
    pub fn sorted(&self) -> Vec<(i64, &Insn)> {
        let mut pairs: Vec<(i64, &Insn)> = self.iter().collect();
        pairs.sort_unstable_by_key(|(addr, _)| *addr);
        pairs
    }
}

impl FromIterator<(i64, Insn)> for InsnMap {
    fn from_iter<T: IntoIterator<Item = (i64, Insn)>>(iter: T) -> InsnMap {
        let mut map = InsnMap::new();
        for (addr, insn) in iter {
            map.insert(addr, insn);
        }
        map
    }
}

/// The result of [`analyze`]: the `Analysis` record of analysis.py, field for
/// field, with the lists already sorted as the Python sorts them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analysis {
    /// The driver image.
    pub image: Vec<u8>,
    /// The Z80 address of the image's first byte.
    pub base: i64,
    /// The entry points the walk started from.
    pub entries: Vec<i64>,
    /// First address past the code.
    pub code_end: i64,
    /// Every instruction reached, keyed by the address it was fetched at.
    pub insns: InsnMap,
    /// The memory accesses, sorted by (site, kind, addr or 0).
    pub accesses: Vec<Access>,
    /// (site, address, text) of each write below `code_end`.
    pub code_writes: Vec<(u16, u16, String)>,
    /// (site, text) of each write whose address is unknown.
    pub unresolved_writes: Vec<(u16, String)>,
    /// (site, direction, port) of each `in` and `out`; the port is `None` for `(c)`.
    pub ports: Vec<(i64, PortDirection, Option<u16>)>,
    /// (site, kind, target) of each indirect transfer; the target is `None`
    /// when unresolved.
    pub indirect: Vec<(i64, String, Option<u16>)>,
    /// (site, target) of each `ld rr,nn; push rr; ret` dispatcher.
    pub push_ret: Vec<(u16, u16)>,
    /// The `im` modes set.
    pub im_modes: BTreeSet<u16>,
    /// Whether an `ei` was reached.
    pub has_ei: bool,
    /// Whether a `di` was reached.
    pub has_di: bool,
    /// How many distinct call sites were reached.
    pub calls: usize,
    /// How many distinct return sites were reached.
    pub returns: usize,
    /// How many states the walk visited.
    pub states: usize,
    /// The addresses below `code_end` no reached instruction covers.
    pub unreached: Vec<i64>,
}

fn python_bool(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

impl Analysis {
    /// The number of instructions reached.
    pub fn instructions(&self) -> usize {
        self.insns.len()
    }

    /// The sum of the reached instructions' lengths.
    pub fn code_bytes(&self) -> i64 {
        self.insns.values().map(|insn| insn.length as i64).sum()
    }

    /// The image size minus `code_end` (negative for an image shorter than
    /// the code range, as in the Python).
    pub fn data_bytes(&self) -> i64 {
        self.image.len() as i64 - self.code_end
    }

    /// The accesses of one class, in the sorted order.
    pub fn accesses_of(&self, cls: AccessClass) -> Vec<&Access> {
        self.accesses
            .iter()
            .filter(|access| access.cls == cls)
            .collect()
    }

    /// The text of build/z80/analysis.txt, exactly as `Analysis.report()`.
    pub fn report(&self) -> String {
        let size = self.image.len() as i128;
        let code_end = self.code_end as i128;
        let mut lines = vec!["z80 analysis".to_string()];
        lines.push(format!(
            "image: base={} size={} code=0000..{} data={}..{}",
            hex(self.base as i128, 4),
            hex(size, 4),
            hex(code_end - 1, 4),
            hex(code_end, 4),
            hex(size - 1, 4)
        ));
        let entries: Vec<String> = self.entries.iter().map(|e| hex(*e as i128, 4)).collect();
        lines.push(format!("entries: {}", entries.join(", ")));
        lines.push(format!("instructions: {}", self.instructions()));
        lines.push(format!("code bytes: {}", self.code_bytes()));
        lines.push(format!("data bytes: {}", self.data_bytes()));
        lines.push(format!(
            "unreached bytes inside the code range: {}",
            self.unreached.len()
        ));
        for addr in &self.unreached {
            lines.push(format!("  unreached {}", hex(*addr as i128, 4)));
        }
        lines.push(format!("calls: {}", self.calls));
        lines.push(format!("returns: {}", self.returns));
        lines.push(format!("states walked: {}", self.states));
        let modes: Vec<String> = self.im_modes.iter().map(u16::to_string).collect();
        let modes = if modes.is_empty() {
            "none".to_string()
        } else {
            modes.join(",")
        };
        lines.push(format!(
            "interrupts: ei={} di={} im={}",
            python_bool(self.has_ei),
            python_bool(self.has_di),
            modes
        ));
        lines.push(String::new());
        lines.push("indirect transfers:".to_string());
        if self.indirect.is_empty() {
            lines.push("  none".to_string());
        }
        for (site, kind, target) in &self.indirect {
            let site = hex(*site as i128, 4);
            match target {
                None => lines.push(format!("  {site} {kind} unresolved")),
                Some(target) => lines.push(format!("  {site} {kind} -> {target:04X}")),
            }
        }
        lines.push("push+ret dispatchers:".to_string());
        if self.push_ret.is_empty() {
            lines.push("  none".to_string());
        }
        for (site, target) in &self.push_ret {
            lines.push(format!("  {site:04X} push+ret -> {target:04X}"));
        }
        lines.push(String::new());
        lines.push("writes into the code range:".to_string());
        if self.code_writes.is_empty() {
            lines.push("  none".to_string());
        }
        for (site, addr, text) in &self.code_writes {
            lines.push(format!("  {site:04X} writes {addr:04X}  {text}"));
        }
        lines.push("unresolved memory writes:".to_string());
        if self.unresolved_writes.is_empty() {
            lines.push("  none".to_string());
        }
        for (site, text) in &self.unresolved_writes {
            lines.push(format!("  {site:04X}  {text}"));
        }
        lines.push(String::new());
        lines.push(format!("port accesses (in/out): {}", self.ports.len()));
        for (site, kind, port) in &self.ports {
            let site = hex(*site as i128, 4);
            match port {
                None => lines.push(format!("  {site} {kind} (c)")),
                Some(port) => lines.push(format!("  {site} {kind} port {port:02X}")),
            }
        }
        for (cls, title) in [
            (AccessClass::Bank, "bank register 0x6000"),
            (AccessClass::Ym, "YM 0x4000-0x4003"),
            (AccessClass::Psg, "PSG 0x7F11"),
            (AccessClass::Mailbox, "mailbox 0x1FEA-0x1FFF"),
        ] {
            let items = self.accesses_of(cls);
            lines.push(String::new());
            lines.push(format!("{title}: {}", items.len()));
            for access in items {
                lines.push(format!(
                    "  {:04X} {} {:04X}  {}",
                    access.site,
                    access.kind,
                    access.addr.unwrap_or(0),
                    access.text
                ));
            }
        }
        lines.join("\n") + "\n"
    }
}

/// The walk's constant tracking: H, L, H', L' as bytes, then IX, IY, BC, DE.
type State = [Option<u16>; 8];

const UNKNOWN: State = [None; 8];

fn key_error(name: &str) -> AnalysisError {
    AnalysisError::Uncaught(Uncaught::new("KeyError", format!("'{name}'")))
}

fn index_of(name: &str) -> Result<usize, AnalysisError> {
    match name {
        "hl" => Ok(0),
        "hl2" => Ok(2),
        "ix" => Ok(4),
        "iy" => Ok(5),
        "bc" => Ok(6),
        "de" => Ok(7),
        _ => Err(key_error(name)),
    }
}

fn get(state: &State, name: &str) -> Result<Option<u16>, AnalysisError> {
    Ok(state[index_of(name)?])
}

fn set(state: &State, name: &str, value: Option<u16>) -> Result<State, AnalysisError> {
    let mut values = *state;
    let index = index_of(name)?;
    if name == "hl" || name == "hl2" {
        values[index] = value.map(|v| (v >> 8) & 0xFF);
        values[index + 1] = value.map(|v| v & 0xFF);
    } else {
        values[index] = value;
    }
    Ok(values)
}

fn hl(state: &State) -> Option<u16> {
    match (state[0], state[1]) {
        (Some(h), Some(l)) => Some((h << 8) | l),
        _ => None,
    }
}

fn pair_value(name: &str, state: &State) -> Result<Option<u16>, AnalysisError> {
    match name {
        "hl" => Ok(hl(state)),
        "hl2" => Ok(match (state[2], state[3]) {
            (Some(h), Some(l)) => Some((h << 8) | l),
            _ => None,
        }),
        _ => get(state, name),
    }
}

const TRACKED_PAIRS: [&str; 5] = ["hl", "ix", "iy", "bc", "de"];

fn step(value: Option<u16>, delta: i16) -> Option<u16> {
    value.map(|v| v.wrapping_add(delta as u16))
}

fn apply(insn: &Insn, state: &State) -> Result<State, AnalysisError> {
    let op = insn.op;
    let dst = insn.dst;
    match op {
        "ld16" => {
            if TRACKED_PAIRS.contains(&dst) {
                return set(state, dst, insn.imm);
            }
            Ok(*state)
        }
        "ld16_mem" | "pop" => {
            if TRACKED_PAIRS.contains(&dst) {
                return set(state, dst, None);
            }
            Ok(*state)
        }
        "ld" => {
            let value = if insn.src == "n" { insn.imm } else { None };
            let mut values = *state;
            match dst {
                "h" => values[0] = value,
                "l" => values[1] = value,
                "b" | "c" | "d" | "e" => {
                    let (pair, index) = if dst == "b" || dst == "c" {
                        ("bc", 6)
                    } else {
                        ("de", 7)
                    };
                    let (Some(value), Some(old)) = (value, state[index]) else {
                        return set(state, pair, None);
                    };
                    let combined = if dst == "b" || dst == "d" {
                        (value << 8) | (old & 0xFF)
                    } else {
                        (old & 0xFF00) | value
                    };
                    return set(state, pair, Some(combined));
                }
                _ => {}
            }
            Ok(values)
        }
        "ex" => {
            if dst == "(sp)" {
                let pair = match insn.src {
                    "hl" => "hl",
                    "ix" => "ix",
                    _ => "iy",
                };
                return set(state, pair, None);
            }
            if dst == "de" {
                let hl_value = hl(state);
                let de = get(state, "de")?;
                let swapped = set(state, "hl", de)?;
                return set(&swapped, "de", hl_value);
            }
            Ok(*state)
        }
        "exx" => Ok([
            state[2], state[3], state[0], state[1], state[4], state[5], None, None,
        ]),
        "inc16" | "dec16" => {
            if !TRACKED_PAIRS.contains(&dst) {
                return Ok(*state);
            }
            let delta = if op == "inc16" { 1 } else { -1 };
            set(state, dst, step(pair_value(dst, state)?, delta))
        }
        "add16" => {
            if !["hl", "ix", "iy"].contains(&dst) {
                return Ok(*state);
            }
            let first = pair_value(dst, state)?;
            let second = pair_value(insn.src, state)?;
            let value = match (first, second) {
                (Some(first), Some(second)) => Some(first.wrapping_add(second)),
                _ => None,
            };
            set(state, dst, value)
        }
        "block" => {
            let delta = insn.disp.unwrap_or(0);
            match dst {
                "ldi" | "ldd" | "ldir" | "lddr" => {
                    let hl_value = pair_value("hl", state)?;
                    let de = get(state, "de")?;
                    let bc = get(state, "bc")?;
                    let next = set(state, "hl", step(hl_value, delta))?;
                    let next = set(&next, "de", step(de, delta))?;
                    set(&next, "bc", step(bc, -1))
                }
                "cpi" | "cpd" | "cpir" | "cpdr" => {
                    let hl_value = pair_value("hl", state)?;
                    let next = set(state, "hl", step(hl_value, delta))?;
                    let bc = get(&next, "bc")?;
                    set(&next, "bc", step(bc, -1))
                }
                "ini" | "ind" | "inir" | "indr" | "outi" | "outd" | "otir" | "otdr" => {
                    let hl_value = pair_value("hl", state)?;
                    let next = set(state, "hl", step(hl_value, delta))?;
                    set(&next, "bc", None)
                }
                _ => Ok(*state),
            }
        }
        _ => Ok(*state),
    }
}

fn operand_address(name: &str, insn: &Insn, state: &State) -> Option<u16> {
    let displaced =
        |value: Option<u16>| value.map(|v| v.wrapping_add(insn.disp.unwrap_or(0) as u16));
    match name {
        "(hl)" => hl(state),
        "(ix+d)" => displaced(state[4]),
        "(iy+d)" => displaced(state[5]),
        "(bc)" => state[6],
        "(de)" => state[7],
        "(nn)" => insn.imm,
        _ => None,
    }
}

fn classify(addr: Option<u16>, code_end: i64, size: usize) -> AccessClass {
    let Some(addr) = addr else {
        return AccessClass::Unknown;
    };
    if (addr as i64) < code_end {
        AccessClass::Code
    } else if (addr as usize) < size {
        AccessClass::Data
    } else if (MAILBOX_START..=MAILBOX_END).contains(&addr) {
        AccessClass::Mailbox
    } else if (YM_START..=YM_END).contains(&addr) {
        AccessClass::Ym
    } else if addr == BANK_REGISTER {
        AccessClass::Bank
    } else if addr == PSG_PORT {
        AccessClass::Psg
    } else if addr >= 0x8000 {
        AccessClass::Window
    } else {
        AccessClass::Ram
    }
}

const MEMORY_NAMES: [&str; 6] = ["(hl)", "(ix+d)", "(iy+d)", "(bc)", "(de)", "(nn)"];
const POINTER_NAMES: [&str; 3] = ["(hl)", "(ix+d)", "(iy+d)"];

fn memory_ops(insn: &Insn) -> Vec<(AccessKind, &'static str)> {
    let dst = insn.dst;
    let src = insn.src;
    match insn.op {
        "ld" => {
            let mut ops = Vec::new();
            if MEMORY_NAMES.contains(&dst) {
                ops.push((AccessKind::Write, dst));
            }
            if MEMORY_NAMES.contains(&src) {
                ops.push((AccessKind::Read, src));
            }
            ops
        }
        "ld16_mem" => vec![(
            if dst == "(nn)" {
                AccessKind::Write
            } else {
                AccessKind::Read
            },
            "(nn)",
        )],
        "ld_mem_a" => {
            if ["(bc)", "(de)", "(nn)"].contains(&dst) {
                vec![(AccessKind::Write, dst)]
            } else if ["(bc)", "(de)", "(nn)"].contains(&src) {
                vec![(AccessKind::Read, src)]
            } else {
                vec![]
            }
        }
        "inc" | "dec" | "rlc" | "rrc" | "rl" | "rr" | "sla" | "sra" | "srl" | "res" | "set" => {
            if POINTER_NAMES.contains(&dst) {
                vec![(AccessKind::Read, dst), (AccessKind::Write, dst)]
            } else {
                vec![]
            }
        }
        "add" | "adc" | "sub" | "sbc" | "and" | "xor" | "or" | "cp" => {
            if POINTER_NAMES.contains(&src) {
                vec![(AccessKind::Read, src)]
            } else {
                vec![]
            }
        }
        "bit" => {
            if POINTER_NAMES.contains(&dst) {
                vec![(AccessKind::Read, dst)]
            } else {
                vec![]
            }
        }
        "rrd" | "rld" => vec![(AccessKind::Read, "(hl)"), (AccessKind::Write, "(hl)")],
        "block" => match dst {
            "ldi" | "ldd" | "ldir" | "lddr" => {
                vec![(AccessKind::Read, "(hl)"), (AccessKind::Write, "(de)")]
            }
            "cpi" | "cpd" | "cpir" | "cpdr" => vec![(AccessKind::Read, "(hl)")],
            "ini" | "ind" | "inir" | "indr" => vec![(AccessKind::Write, "(hl)")],
            "outi" | "outd" | "otir" | "otdr" => vec![(AccessKind::Read, "(hl)")],
            _ => vec![],
        },
        _ => vec![],
    }
}

fn block_expansion(insn: &Insn, state: &State) -> Vec<(AccessKind, u16)> {
    if insn.op != "block" {
        return Vec::new();
    }
    let direction = insn.disp.unwrap_or(0) as i32;
    let hl_value = hl(state);
    let de = state[7];
    let bc = state[6];
    let Some(bc) = bc.filter(|&bc| bc != 0 && bc <= 256) else {
        return Vec::new();
    };
    let at = |base: u16, offset: i32| (base as i32 + offset) as u16;
    let mut ops = Vec::new();
    for index in 0..bc as i32 {
        let offset = index * direction;
        match insn.dst {
            "ldi" | "ldd" | "ldir" | "lddr" => {
                if let Some(hl_value) = hl_value {
                    ops.push((AccessKind::Read, at(hl_value, offset)));
                }
                if let Some(de) = de {
                    ops.push((AccessKind::Write, at(de, offset)));
                }
            }
            "cpi" | "cpd" | "cpir" | "cpdr" | "outi" | "outd" | "otir" | "otdr" => {
                if let Some(hl_value) = hl_value {
                    ops.push((AccessKind::Read, at(hl_value, offset)));
                }
            }
            "ini" | "ind" | "inir" | "indr" => {
                if let Some(hl_value) = hl_value {
                    ops.push((AccessKind::Write, at(hl_value, offset)));
                }
            }
            _ => {}
        }
    }
    ops
}

struct Walker<'a> {
    image: &'a [u8],
    base: i64,
    code_end: i64,
    insns: InsnMap,
    accesses: HashSet<Access>,
    code_writes: Vec<(u16, u16, String)>,
    unresolved_writes: Vec<(u16, String)>,
    indirect: Vec<(i64, String, Option<u16>)>,
    im_modes: BTreeSet<u16>,
    has_ei: bool,
    has_di: bool,
    call_sites: HashSet<u16>,
    ret_sites: HashSet<u16>,
    seen: HashSet<(i64, State, Vec<u16>)>,
    state_count: usize,
}

struct Continuation {
    addr: i64,
    state: State,
    rets: Vec<u16>,
}

impl Walker<'_> {
    fn fetch(&mut self, addr: i64) -> Result<Insn, AnalysisError> {
        if let Some(insn) = self.insns.get(addr) {
            return Ok(insn.clone());
        }
        let insn = decode(self.image, addr, self.base).map_err(|error| match error {
            DecodeError::Unsupported { .. } => AnalysisError::Error(error.to_string()),
            DecodeError::Short { .. } => {
                AnalysisError::Error(format!("cannot decode {}: {error}", hex(addr as i128, 4)))
            }
        })?;
        self.insns.insert(addr, insn.clone());
        Ok(insn)
    }

    fn add(&mut self, insn: &Insn, kind: AccessKind, addr: Option<u16>) {
        let cls = classify(addr, self.code_end, self.image.len());
        self.accesses.insert(Access {
            site: insn.addr,
            kind,
            addr,
            cls,
            text: insn.text.clone(),
        });
        if kind == AccessKind::Write {
            match addr {
                None => self.unresolved_writes.push((insn.addr, insn.text.clone())),
                Some(addr) if (addr as i64) < self.code_end => {
                    self.code_writes.push((insn.addr, addr, insn.text.clone()))
                }
                Some(_) => {}
            }
        }
    }

    fn record(&mut self, insn: &Insn, state: &State) {
        for (kind, operand) in memory_ops(insn) {
            self.add(insn, kind, operand_address(operand, insn, state));
        }
        for (kind, addr) in block_expansion(insn, state) {
            self.add(insn, kind, Some(addr));
        }
    }

    /// `walk` from analysis.py with its recursion turned into a stack of the
    /// points where each recursive call would have returned to, so the visit
    /// order (and every list the walk appends to) is the Python order.
    fn walk(&mut self, entry: i64) -> Result<(), AnalysisError> {
        let mut pending = vec![Continuation {
            addr: entry,
            state: UNKNOWN,
            rets: Vec::new(),
        }];
        while let Some(Continuation {
            mut addr,
            mut state,
            mut rets,
        }) = pending.pop()
        {
            loop {
                if !self.seen.insert((addr, state, rets.clone())) {
                    break;
                }
                self.state_count += 1;
                if self.state_count > MAX_STATES {
                    return Err(AnalysisError::Error(format!(
                        "state explosion at {}; the analysis would not terminate",
                        hex(addr as i128, 4)
                    )));
                }
                if addr >= self.image.len() as i64 {
                    self.indirect.push((addr, "jump-out".to_string(), None));
                    break;
                }
                let insn = self.fetch(addr)?;
                self.record(&insn, &state);
                match insn.op {
                    "ei" => self.has_ei = true,
                    "di" => self.has_di = true,
                    "im" => {
                        self.im_modes.insert(insn.imm.unwrap_or(0));
                    }
                    _ => {}
                }
                let next_addr = insn.next_addr();
                let target = insn.target.unwrap_or(0) as i64;
                let mut descend = |into: Continuation, resume: Continuation| {
                    pending.push(resume);
                    into
                };
                let next: Continuation = match insn.op {
                    "call" => {
                        self.call_sites.insert(insn.addr);
                        let mut called_rets = rets.clone();
                        called_rets.push(next_addr);
                        if insn.cond.is_some() {
                            descend(
                                Continuation {
                                    addr: target,
                                    state,
                                    rets: called_rets,
                                },
                                Continuation {
                                    addr: next_addr as i64,
                                    state,
                                    rets,
                                },
                            )
                        } else {
                            Continuation {
                                addr: target,
                                state: apply(&insn, &state)?,
                                rets: called_rets,
                            }
                        }
                    }
                    "jp" if ["(hl)", "(ix)", "(iy)"].contains(&insn.dst) => {
                        let value = pair_value(&insn.dst[1..insn.dst.len() - 1], &state)?;
                        let kind = format!("jp {}", insn.dst);
                        let Some(value) = value else {
                            self.indirect.push((insn.addr as i64, kind, None));
                            break;
                        };
                        self.indirect.push((insn.addr as i64, kind, Some(value)));
                        Continuation {
                            addr: value as i64,
                            state: apply(&insn, &state)?,
                            rets,
                        }
                    }
                    "jp" | "jr" | "djnz" => {
                        if insn.cond.is_some() || insn.op == "djnz" {
                            let resume = Continuation {
                                addr: next_addr as i64,
                                state: apply(&insn, &state)?,
                                rets: rets.clone(),
                            };
                            descend(
                                Continuation {
                                    addr: target,
                                    state,
                                    rets,
                                },
                                resume,
                            )
                        } else {
                            Continuation {
                                addr: target,
                                state: apply(&insn, &state)?,
                                rets,
                            }
                        }
                    }
                    "rst" => {
                        self.call_sites.insert(insn.addr);
                        if target >= self.image.len() as i64 {
                            self.indirect
                                .push((insn.addr as i64, "rst".to_string(), None));
                            break;
                        }
                        rets.push(next_addr);
                        Continuation {
                            addr: target,
                            state: apply(&insn, &state)?,
                            rets,
                        }
                    }
                    "ret" | "reti" | "retn" => {
                        self.ret_sites.insert(insn.addr);
                        if let Some(cond) = insn.cond {
                            let resume = Continuation {
                                addr: next_addr as i64,
                                state: apply(&insn, &state)?,
                                rets: rets.clone(),
                            };
                            match rets.split_last() {
                                Some((&back, outer)) => descend(
                                    Continuation {
                                        addr: back as i64,
                                        state,
                                        rets: outer.to_vec(),
                                    },
                                    resume,
                                ),
                                None => {
                                    self.indirect.push((
                                        insn.addr as i64,
                                        format!("ret {cond}"),
                                        None,
                                    ));
                                    resume
                                }
                            }
                        } else {
                            let Some(back) = rets.pop() else {
                                self.indirect
                                    .push((insn.addr as i64, "ret".to_string(), None));
                                break;
                            };
                            Continuation {
                                addr: back as i64,
                                state: apply(&insn, &state)?,
                                rets,
                            }
                        }
                    }
                    "halt" => break,
                    _ => Continuation {
                        addr: next_addr as i64,
                        state: apply(&insn, &state)?,
                        rets,
                    },
                };
                addr = next.addr;
                state = next.state;
                rets = next.rets;
            }
        }
        Ok(())
    }
}

fn sorted_indirect(
    indirect: Vec<(i64, String, Option<u16>)>,
) -> Result<Vec<(i64, String, Option<u16>)>, AnalysisError> {
    let unique: BTreeSet<(i64, String, Option<u16>)> = indirect.into_iter().collect();
    let sorted: Vec<_> = unique.into_iter().collect();
    for pair in sorted.windows(2) {
        let (first, second) = (&pair[0], &pair[1]);
        if first.0 == second.0 && first.1 == second.1 && first.2.is_none() != second.2.is_none() {
            return Err(AnalysisError::Uncaught(Uncaught::new(
                "TypeError",
                "'<' not supported between instances of 'NoneType' and 'int'".to_string(),
            )));
        }
    }
    Ok(sorted)
}

/// Walks the driver image from each entry point as analysis.py's `analyze`
/// does, tracking the constant register pairs to resolve memory accesses and
/// indirect jumps.
///
/// `base` is the Z80 address of `image[0]`; `code_end` defaults to
/// [`CODE_END_DEFAULT`].
///
/// # Errors
///
/// [`AnalysisError::Error`] for an undecodable instruction or a walk past
/// [`MAX_STATES`]; [`AnalysisError::Uncaught`] where the Python raises an
/// exception it does not catch.
pub fn analyze(
    image: &[u8],
    base: i64,
    entries: &[i64],
    code_end: Option<i64>,
) -> Result<Analysis, AnalysisError> {
    let code_end = code_end.unwrap_or(CODE_END_DEFAULT);
    let mut walker = Walker {
        image,
        base,
        code_end,
        insns: InsnMap::new(),
        accesses: HashSet::new(),
        code_writes: Vec::new(),
        unresolved_writes: Vec::new(),
        indirect: Vec::new(),
        im_modes: BTreeSet::new(),
        has_ei: false,
        has_di: false,
        call_sites: HashSet::new(),
        ret_sites: HashSet::new(),
        seen: HashSet::new(),
        state_count: 0,
    };
    for &entry in entries {
        walker.walk(entry)?;
    }
    let insns = walker.insns;
    let mut accesses: Vec<Access> = walker.accesses.into_iter().collect();
    accesses.sort_by(|a, b| {
        (a.site, a.kind, a.addr.unwrap_or(0))
            .cmp(&(b.site, b.kind, b.addr.unwrap_or(0)))
            .then_with(|| a.cmp(b))
    });
    let code_writes: BTreeSet<_> = walker.code_writes.into_iter().collect();
    let unresolved_writes: BTreeSet<_> = walker.unresolved_writes.into_iter().collect();
    let indirect = sorted_indirect(walker.indirect)?;
    let ports = find_ports(&insns);
    let push_ret = find_push_ret(&insns);
    let unreached = unreached_bytes(&insns, code_end);
    Ok(Analysis {
        image: image.to_vec(),
        base,
        entries: entries.to_vec(),
        code_end,
        accesses,
        code_writes: code_writes.into_iter().collect(),
        unresolved_writes: unresolved_writes.into_iter().collect(),
        ports,
        indirect,
        push_ret,
        im_modes: walker.im_modes,
        has_ei: walker.has_ei,
        has_di: walker.has_di,
        calls: walker.call_sites.len(),
        returns: walker.ret_sites.len(),
        states: walker.state_count,
        unreached,
        insns,
    })
}

fn find_ports(insns: &InsnMap) -> Vec<(i64, PortDirection, Option<u16>)> {
    let mut ports = Vec::new();
    for (addr, insn) in insns.sorted() {
        if insn.op == "in" {
            let port = if insn.src == "(n)" { insn.imm } else { None };
            ports.push((addr, PortDirection::In, port));
        } else if insn.op == "out" {
            let port = if insn.dst == "(n)" { insn.imm } else { None };
            ports.push((addr, PortDirection::Out, port));
        }
    }
    ports
}

fn find_push_ret(insns: &InsnMap) -> Vec<(u16, u16)> {
    let mut by_next: BTreeMap<i64, &Insn> = BTreeMap::new();
    for insn in insns.values() {
        by_next.entry(insn.next_addr() as i64).or_insert(insn);
    }
    let mut found = Vec::new();
    for (addr, insn) in insns.sorted() {
        if insn.op != "push" {
            continue;
        }
        let Some(previous) = by_next.get(&addr) else {
            continue;
        };
        if previous.op != "ld16" || previous.dst != insn.dst {
            continue;
        }
        let Some(following) = insns.get(insn.next_addr() as i64) else {
            continue;
        };
        if !["ret", "reti", "retn"].contains(&following.op) {
            continue;
        }
        found.push((insn.addr, previous.imm.unwrap_or(0)));
    }
    found
}

fn unreached_bytes(insns: &InsnMap, code_end: i64) -> Vec<i64> {
    let size = code_end.max(0) as usize;
    let mut covered = vec![false; size];
    for insn in insns.values() {
        for offset in 0..insn.length as usize {
            let pos = insn.addr as usize + offset;
            if pos < size {
                covered[pos] = true;
            }
        }
    }
    (0..size as i64)
        .filter(|&addr| !covered[addr as usize])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report_of(image: &[u8], entries: &[i64]) -> String {
        let code_end = image.len() as i64;
        match analyze(image, 0, entries, Some(code_end)) {
            Ok(analysis) => analysis.report(),
            Err(error) => panic!("analysis failed: {error}"),
        }
    }

    fn error_of(image: &[u8], entries: &[i64]) -> AnalysisError {
        match analyze(image, 0, entries, Some(image.len() as i64)) {
            Ok(_) => panic!("analysis succeeded"),
            Err(error) => error,
        }
    }

    const EMPTY_TAIL: &str = "\nport accesses (in/out): 0\n\nbank register 0x6000: 0\n\nYM 0x4000-0x4003: 0\n\nPSG 0x7F11: 0\n\nmailbox 0x1FEA-0x1FFF: 0\n";

    #[test]
    fn enum_strings_are_the_python_strings() {
        // Arrange
        let kinds = [AccessKind::Read, AccessKind::Write];
        let directions = [PortDirection::In, PortDirection::Out];

        // Act
        let kind_texts: Vec<String> = kinds.iter().map(ToString::to_string).collect();
        let direction_texts: Vec<&str> = directions.iter().map(|d| d.as_str()).collect();

        // Assert
        assert_eq!(kind_texts, ["read", "write"]);
        assert!(AccessKind::Read < AccessKind::Write);
        assert_eq!(direction_texts, ["in", "out"]);
        assert_eq!(AccessClass::Mailbox.to_string(), "mailbox");
        assert_eq!(AccessClass::Unknown.as_str(), "unknown");
    }

    #[test]
    fn classify_follows_the_memory_map() {
        // Arrange
        let cases = [
            (None, AccessClass::Unknown),
            (Some(0x0010), AccessClass::Code),
            (Some(0x0300), AccessClass::Data),
            (Some(0x1FEA), AccessClass::Mailbox),
            (Some(0x4002), AccessClass::Ym),
            (Some(0x6000), AccessClass::Bank),
            (Some(0x7F11), AccessClass::Psg),
            (Some(0x8000), AccessClass::Window),
            (Some(0x1000), AccessClass::Ram),
        ];

        // Act
        let classes: Vec<AccessClass> = cases
            .iter()
            .map(|(addr, _)| classify(*addr, 0x0100, 0x0400))
            .collect();

        // Assert
        let expected: Vec<AccessClass> = cases.iter().map(|(_, class)| *class).collect();
        assert_eq!(classes, expected);
    }

    #[test]
    fn insn_map_keeps_insertion_order_and_sorts_on_request() {
        // Arrange
        let nop = |addr: i64| match decode(&[0x00], addr, addr) {
            Ok(insn) => insn,
            Err(error) => panic!("{error}"),
        };
        let mut map: InsnMap = [(5, nop(5)), (-1, nop(-1))].into_iter().collect();

        // Act
        map.insert(5, nop(5));
        map.insert(2, nop(2));

        // Assert
        let order: Vec<i64> = map.iter().map(|(addr, _)| addr).collect();
        let sorted: Vec<i64> = map.sorted().iter().map(|(addr, _)| *addr).collect();
        assert_eq!(order, [5, -1, 2]);
        assert_eq!(sorted, [-1, 2, 5]);
        assert_eq!(map.len(), 3);
        assert!(!map.is_empty() && map.contains_key(-1) && map.get(7).is_none());
        assert_eq!(map.values().count(), 3);
    }

    #[test]
    fn a_constant_pointer_resolves_a_ym_write() {
        // Arrange
        let image = [0x21, 0x00, 0x40, 0x77, 0x76];

        // Act
        let analysis = analyze(&image, 0, &[0], Some(5));

        // Assert
        let Ok(analysis) = analysis else {
            panic!("analysis failed")
        };
        assert_eq!(analysis.instructions(), 3);
        assert_eq!(analysis.code_bytes(), 5);
        assert_eq!(analysis.data_bytes(), 0);
        assert_eq!(analysis.accesses_of(AccessClass::Ym).len(), 1);
        assert!(analysis.report().ends_with(
            "\nYM 0x4000-0x4003: 1\n  0003 write 4000  ld (hl),a\n\nPSG 0x7F11: 0\n\nmailbox 0x1FEA-0x1FFF: 0\n"
        ));
    }

    #[test]
    fn report_matches_the_python_for_a_push_ret_dispatcher() {
        // Arrange
        let image = [0x21, 0x05, 0x00, 0xE5, 0xC9, 0x76];

        // Act
        let report = report_of(&image, &[0]);

        // Assert
        let expected = "z80 analysis\nimage: base=0000 size=0006 code=0000..0005 data=0006..0005\nentries: 0000\ninstructions: 3\ncode bytes: 5\ndata bytes: 0\nunreached bytes inside the code range: 1\n  unreached 0005\ncalls: 0\nreturns: 1\nstates walked: 3\ninterrupts: ei=False di=False im=none\n\nindirect transfers:\n  0004 ret unresolved\npush+ret dispatchers:\n  0003 push+ret -> 0005\n\nwrites into the code range:\n  none\nunresolved memory writes:\n  none\n".to_string() + EMPTY_TAIL;
        assert_eq!(report, expected);
    }

    #[test]
    fn report_lists_ports_and_interrupt_modes() {
        // Arrange
        let image = [
            0xDB, 0x10, 0xD3, 0x7F, 0xED, 0x78, 0xF3, 0xFB, 0xED, 0x56, 0x76,
        ];

        // Act
        let report = report_of(&image, &[0]);

        // Assert
        assert!(report.contains("\ninterrupts: ei=True di=True im=1\n"));
        assert!(report.contains(
            "\nport accesses (in/out): 3\n  0000 in port 10\n  0002 out port 7F\n  0004 in (c)\n"
        ));
    }

    #[test]
    fn calls_and_returns_count_sites() {
        // Arrange
        let image = [0xCD, 0x04, 0x00, 0x76, 0xC9];

        // Act
        let report = report_of(&image, &[0]);

        // Assert
        assert!(report.contains("\ncalls: 1\nreturns: 1\nstates walked: 3\n"));
    }

    #[test]
    fn add_hl_sp_raises_the_python_key_error() {
        // Arrange
        let image = [0x39, 0x76];

        // Act
        let error = error_of(&image, &[0]);

        // Assert
        assert_eq!(
            error,
            AnalysisError::Uncaught(Uncaught::new("KeyError", "'sp'".to_string()))
        );
    }

    #[test]
    fn resolved_and_unresolved_jumps_at_one_site_cannot_be_sorted() {
        // Arrange
        let image = [0x21, 0x08, 0x00, 0xE9, 0, 0, 0, 0, 0x76];

        // Act
        let error = error_of(&image, &[0, 3]);

        // Assert
        let AnalysisError::Uncaught(uncaught) = error else {
            panic!("expected an uncaught exception")
        };
        assert_eq!(uncaught.kind(), "TypeError");
    }

    #[test]
    fn a_counting_loop_is_a_state_explosion() {
        // Arrange
        let image = [0x01, 0, 0, 0x03, 0, 0, 0, 0x18, 0xFA];

        // Act
        let error = error_of(&image, &[0]);

        // Assert
        assert_eq!(
            error.to_string(),
            "state explosion at 0007; the analysis would not terminate"
        );
    }

    #[test]
    fn a_truncated_instruction_names_both_addresses() {
        // Arrange
        let image = [0x21];

        // Act
        let error = error_of(&image, &[0]);

        // Assert
        assert_eq!(
            error.to_string(),
            "cannot decode 0000: truncated instruction at 0001"
        );
    }
}
