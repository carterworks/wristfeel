//! The reasoned half of the indirect-target database, `db/indirect_sites.txt`:
//! a port of `tools/m68k/indirect_db.py`.
//!
//! Every line is `RECORD FIELD... [-- free text]` and `#` starts a comment;
//! the record grammar is documented in the Python module. Parsing reproduces
//! the Python's error messages and the order in which it evaluates fields, so
//! a bad line reports the same first error.

use std::collections::BTreeSet;

use m68k_core::{Flow, Image, decode, mask};

use crate::error::{Error, ErrorKind};
use crate::jumptables::TableKind;
use crate::objscript;
use crate::ordered::IndexMap;
use crate::python::{hex06, parse_int, repr_str, split_whitespace, splitlines, strip};

/// The database's file name under `db/`.
pub const FILE_NAME: &str = "indirect_sites.txt";
/// Every table kind, in the Python's order.
pub const TABLE_KINDS: [SlotKind; 4] = [
    SlotKind::Bra,
    SlotKind::Long,
    SlotKind::Woff,
    SlotKind::Uwoff,
];
/// Every bound reason, in the Python's order (the order of its error message).
pub const BOUND_KINDS: [BoundKind; 9] = [
    BoundKind::Limit,
    BoundKind::Writers,
    BoundKind::Next,
    BoundKind::Invalid,
    BoundKind::Bytes,
    BoundKind::Ctl,
    BoundKind::Inline,
    BoundKind::Sibling,
    BoundKind::Peer,
];
/// The bound reasons that prove the index range rather than infer it.
pub const PROVEN_BOUNDS: [BoundKind; 2] = [BoundKind::Limit, BoundKind::Writers];
/// Every field state, in the Python's order.
pub const FIELD_STATES: [FieldState; 3] = [FieldState::Closed, FieldState::Hand, FieldState::Open];

fn db_error(message: String) -> Error {
    Error::new(ErrorKind::DbError, message)
}

macro_rules! spelled_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$variant_meta:meta])* $variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name {
            $($(#[$variant_meta])* $variant),+
        }

        impl $name {
            /// The spelling used in the database file.
            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            /// The value spelled `text` in the database file, if any.
            pub fn from_name(text: &str) -> Option<$name> {
                match text {
                    $($text => Some($name::$variant),)+
                    _ => None,
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
    };
}

spelled_enum! {
    /// What the slots of a `table` record hold.
    SlotKind {
        /// The slots are branch instructions; the slots themselves are targets.
        Bra => "bra",
        /// 32-bit code addresses.
        Long => "long",
        /// Signed 16-bit offsets from the table base.
        Woff => "woff",
        /// Unsigned 16-bit offsets from the table base.
        Uwoff => "uwoff",
    }
}

impl SlotKind {
    /// The kind the jump-table scanner uses for a table of these slots.
    pub fn scanner_kind(self) -> TableKind {
        match self {
            SlotKind::Bra => TableKind::Branch,
            SlotKind::Long => TableKind::Long,
            SlotKind::Woff | SlotKind::Uwoff => TableKind::Offset,
        }
    }
}

spelled_enum! {
    /// Why a `table` record has the length it has.
    BoundKind {
        /// An instruction limits the index (proven).
        Limit => "limit",
        /// The closed set of instructions that write the index (proven).
        Writers => "writers",
        /// Another table or known code starts at the table's end.
        Next => "next",
        /// The slot at the table's end is not a valid entry.
        Invalid => "invalid",
        /// The index is a byte read from a table of bytes.
        Bytes => "bytes",
        /// The last slot is a single `rts` or `jmp`.
        Ctl => "ctl",
        /// The last slot starts in-function code after the branch slots.
        Inline => "inline",
        /// The table reads the same RAM index as a sibling table.
        Sibling => "sibling",
        /// A byte table with the same RAM index ends before analysed code.
        Peer => "peer",
    }
}

impl BoundKind {
    /// Whether the bound proves the index range (`PROVEN_BOUNDS`).
    pub fn is_proven(self) -> bool {
        PROVEN_BOUNDS.contains(&self)
    }
}

spelled_enum! {
    /// How far a `field` record's routine pointer is closed.
    FieldState {
        /// Every writer is a `const` line or a table read of this site.
        Closed => "closed",
        /// Closed by a hand-reviewed argument the gate cannot re-derive.
        Hand => "hand",
        /// Writers exist that store values the analysis cannot bound.
        Open => "open",
    }
}

spelled_enum! {
    /// The shape of an object-script walk root.
    RootKind {
        /// `M:TABLE:N`, a master table of N block offsets.
        Master => "M",
        /// `B:BLOCK`, a block of count+1 script offsets.
        Block => "B",
        /// `S:START`, a single script.
        Start => "S",
    }
}

spelled_enum! {
    /// What produces the out-of-table index of a `beyond` record.
    BeyondSource {
        /// Constant writers of the index.
        Writer => "writer",
        /// The declared value domain of the index variable.
        Domain => "domain",
        /// The reach of a sibling table on the same index.
        Sibling => "sibling",
    }
}

/// The kind `SiteDb::describe` reports for a site, from its first record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RecordKind {
    /// A `table` record of this slot kind, or `long` for a `list` record.
    Slots(SlotKind),
    /// A `walk` record.
    Walk,
    /// A `range` record.
    Range,
    /// Only `const` (or no) records.
    Const,
}

impl RecordKind {
    /// The Python spelling: the slot kind, `walk`, `range` or `const`.
    pub fn as_str(self) -> &'static str {
        match self {
            RecordKind::Slots(kind) => kind.as_str(),
            RecordKind::Walk => "walk",
            RecordKind::Range => "range",
            RecordKind::Const => "const",
        }
    }

    /// The kind the analysis's `Table` takes (`SCANNER_KINDS` applied).
    pub fn scanner_kind(self) -> TableKind {
        match self {
            RecordKind::Slots(kind) => kind.scanner_kind(),
            RecordKind::Walk => TableKind::Walk,
            RecordKind::Range => TableKind::Range,
            RecordKind::Const => TableKind::Const,
        }
    }
}

/// A `table SITE KIND BASE STRIDE COUNT BOUND [via@ADDR]` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRecord {
    /// The indirect jump or call.
    pub site: i64,
    /// What the slots hold.
    pub kind: SlotKind,
    /// Address of the first slot.
    pub base: i64,
    /// Bytes per slot: 2, 4, 6 or 8.
    pub stride: i64,
    /// Number of slots, 1 to 4096.
    pub count: i64,
    /// Why the table ends where it does.
    pub bound: BoundKind,
    /// The addresses cited after `BOUND@`.
    pub cited: Vec<i64>,
    /// The instruction that reads the table, when that is not the site.
    pub via: Option<i64>,
    /// 1-based line number in the file.
    pub line: usize,
}

impl TableRecord {
    /// The address of every slot, in order.
    pub fn slots(&self) -> Vec<i64> {
        (0..self.count.max(0))
            .map(|index| self.base + index * self.stride)
            .collect()
    }

    /// The code address every slot reaches, read from `image`.
    ///
    /// # Errors
    ///
    /// A `TypeError` with the Python's message when a slot lies outside the
    /// image (Python's `read_long`/`read_word` return `None` there).
    pub fn targets(&self, image: &Image) -> Result<Vec<i64>, Error> {
        let mut found = Vec::new();
        for slot in self.slots() {
            match self.kind {
                SlotKind::Bra => found.push(slot),
                SlotKind::Long => {
                    let value = image
                        .read_long(slot)
                        .ok_or_else(|| Error::none_operand('&', true))?;
                    found.push(value as i64 & 0xFF_FFFF);
                }
                SlotKind::Woff => {
                    let word = image
                        .read_word(slot)
                        .ok_or_else(|| Error::none_operand('&', true))?;
                    let offset = crate::jumptables::signed_word(word as i64);
                    found.push(mask(self.base + offset) as i64);
                }
                SlotKind::Uwoff => {
                    let word = image
                        .read_word(slot)
                        .ok_or_else(|| Error::none_operand('+', false))?;
                    found.push(mask(self.base + word as i64) as i64);
                }
            }
        }
        Ok(found)
    }
}

/// A `list SITE BASE STRIDE COUNT term@END [via@ADDR]` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRecord {
    /// The indirect call.
    pub site: i64,
    /// Address of the first record.
    pub base: i64,
    /// Bytes per record.
    pub stride: i64,
    /// Number of records.
    pub count: i64,
    /// The addresses cited after `term@`.
    pub cited: Vec<i64>,
    /// The instruction that reads the list, when that is not the site.
    pub via: Option<i64>,
    /// 1-based line number in the file.
    pub line: usize,
}

impl ListRecord {
    /// The first long of every record, masked to 24 bits.
    ///
    /// # Errors
    ///
    /// A `TypeError` with the Python's message when a record lies outside the
    /// image.
    pub fn targets(&self, image: &Image) -> Result<Vec<i64>, Error> {
        (0..self.count.max(0))
            .map(|index| {
                image
                    .read_long(self.base + index * self.stride)
                    .map(|value| value as i64 & 0xFF_FFFF)
                    .ok_or_else(|| Error::none_operand('&', true))
            })
            .collect()
    }
}

/// One root of a `walk` record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Root {
    /// The root's shape.
    pub kind: RootKind,
    /// The table, block or script address.
    pub addr: i64,
    /// Number of block offsets of a master table; 0 for the other kinds.
    pub count: i64,
}

/// A `walk SITE call|obj:+DISP interp@SITE ROOTS` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WalkRecord {
    /// `call` or `obj:+DISP`: which targets of the walk the site takes.
    pub role: String,
    /// The interpreter's dispatch site.
    pub interp: i64,
    /// Where the walk starts.
    pub roots: Vec<Root>,
    /// 1-based line number in the file.
    pub line: usize,
}

/// A `range SITE START END irq@ADDR` record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangeRecord {
    /// First instruction of the range.
    pub start: i64,
    /// Last instruction of the range.
    pub end: i64,
    /// The instruction that stores the interrupted PC.
    pub irq: i64,
    /// 1-based line number in the file.
    pub line: usize,
}

/// A `field SITE closed|hand|open WHERE` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldRecord {
    /// How far the pointer's writers are closed.
    pub state: FieldState,
    /// `abs:ADDRESS`, `obj:+DISP` or `arg:REG`.
    pub location: String,
    /// 1-based line number in the file.
    pub line: usize,
}

/// A `const SITE TARGET writer@ADDR[+DISP],...` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstRecord {
    /// The routine address stored.
    pub target: i64,
    /// Every writer and its optional record displacement.
    pub writers: Vec<(i64, Option<i64>)>,
    /// 1-based line number in the file.
    pub line: usize,
}

/// A `spec SITE TARGET RULE from@ADDR` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecRecord {
    /// The speculative routine.
    pub target: i64,
    /// The inference that found it.
    pub rule: String,
    /// The addresses cited after `from@`.
    pub origin: Vec<i64>,
    /// 1-based line number in the file.
    pub line: usize,
}

/// An `open SITE WHY` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenRecord {
    /// Why the target set is incomplete.
    pub why: String,
    /// 1-based line number in the file.
    pub line: usize,
}

/// A `sibling SITE OTHER -- WHY` record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiblingRecord {
    /// The site whose table reads the same RAM variable.
    pub other: i64,
    /// 1-based line number in the file.
    pub line: usize,
}

/// A `beyond SITE VALUE TARGET|crash SOURCE` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BeyondRecord {
    /// The out-of-table index.
    pub value: i64,
    /// Where the original jumps for it, or `None` for `crash`.
    pub target: Option<i64>,
    /// What produces the index.
    pub source_kind: BeyondSource,
    /// The addresses cited after `SOURCE@`.
    pub source: Vec<i64>,
    /// 1-based line number in the file.
    pub line: usize,
}

/// A `domain VAR LO-HI[,LO-HI] -- WHY` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DomainRecord {
    /// Every value the variable can hold. Python keeps a frozenset; this keeps
    /// them sorted, which is the only order any reader uses.
    pub values: BTreeSet<i64>,
    /// 1-based line number in the file.
    pub line: usize,
}

/// A parsed `indirect_sites.txt`: every record kind keyed by site (or by
/// variable for domains, by line for notes), in file order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SiteDb {
    /// `table` records.
    pub tables: IndexMap<i64, Vec<TableRecord>>,
    /// `field` records; a later line replaces an earlier one in place.
    pub fields: IndexMap<i64, FieldRecord>,
    /// `const` records.
    pub consts: IndexMap<i64, Vec<ConstRecord>>,
    /// `spec` records; `None` is the site `-`.
    pub specs: IndexMap<Option<i64>, Vec<SpecRecord>>,
    /// `open` records.
    pub open: IndexMap<i64, OpenRecord>,
    /// `noise` records: site to target to line.
    pub noise: IndexMap<i64, IndexMap<i64, usize>>,
    /// `list` records.
    pub lists: IndexMap<i64, Vec<ListRecord>>,
    /// `walk` records.
    pub walks: IndexMap<i64, Vec<WalkRecord>>,
    /// `range` records.
    pub ranges: IndexMap<i64, Vec<RangeRecord>>,
    /// `sibling` records.
    pub siblings: IndexMap<i64, SiblingRecord>,
    /// `beyond` records.
    pub beyonds: IndexMap<i64, Vec<BeyondRecord>>,
    /// `domain` records keyed by variable address.
    pub domains: IndexMap<i64, DomainRecord>,
    /// The stripped `-- text` of every line that has one, by line number.
    pub notes: IndexMap<usize, String>,
}

impl SiteDb {
    /// An empty database, as when the file is missing.
    pub fn new() -> SiteDb {
        SiteDb::default()
    }

    /// Every site named by a table, field, const, spec, open, noise, list,
    /// walk or range record, sorted.
    ///
    /// Python raises `TypeError` when a `spec -` site meets integer sites;
    /// here `None` sorts first instead.
    pub fn all_sites(&self) -> Vec<Option<i64>> {
        let mut sites: BTreeSet<Option<i64>> = BTreeSet::new();
        sites.extend(self.tables.keys().map(|&site| Some(site)));
        sites.extend(self.fields.keys().map(|&site| Some(site)));
        sites.extend(self.consts.keys().map(|&site| Some(site)));
        sites.extend(self.specs.keys().copied());
        sites.extend(self.open.keys().map(|&site| Some(site)));
        sites.extend(self.noise.keys().map(|&site| Some(site)));
        sites.extend(self.lists.keys().map(|&site| Some(site)));
        sites.extend(self.walks.keys().map(|&site| Some(site)));
        sites.extend(self.ranges.keys().map(|&site| Some(site)));
        sites.into_iter().collect()
    }

    /// Every speculative target, sorted and unique.
    pub fn spec_targets(&self) -> Vec<i64> {
        let targets: BTreeSet<i64> = self
            .specs
            .values()
            .flat_map(|items| items.iter().map(|item| item.target))
            .collect();
        targets.into_iter().collect()
    }

    /// Whether `site` has an `open` record or an `open` field.
    pub fn is_open(&self, site: i64) -> bool {
        self.open.contains_key(&site)
            || self
                .fields
                .get(&site)
                .is_some_and(|field| field.state == FieldState::Open)
    }

    /// Every site with a table, list, walk or range record, sorted.
    pub fn record_sites(&self) -> Vec<i64> {
        let mut sites: BTreeSet<i64> = BTreeSet::new();
        sites.extend(self.tables.keys().copied());
        sites.extend(self.lists.keys().copied());
        sites.extend(self.walks.keys().copied());
        sites.extend(self.ranges.keys().copied());
        sites.into_iter().collect()
    }

    /// Every target a reasoned record of `site` gives, sorted and unique.
    ///
    /// # Errors
    ///
    /// The Python's `TypeError` when a table or list reads outside `image`,
    /// and any error of an object-script walk.
    pub fn reasoned_targets(&self, site: i64, image: &Image) -> Result<Vec<i64>, Error> {
        let mut targets = BTreeSet::new();
        for record in self.tables.get(&site).into_iter().flatten() {
            targets.extend(record.targets(image)?);
        }
        for record in self.lists.get(&site).into_iter().flatten() {
            targets.extend(record.targets(image)?);
        }
        for record in self.walks.get(&site).into_iter().flatten() {
            let result = objscript::walk(image, record.interp, &record.roots)?;
            if let Some(found) = result.roles.get(&record.role) {
                targets.extend(found.iter().copied());
            }
        }
        for record in self.ranges.get(&site).into_iter().flatten() {
            targets.extend(instruction_starts(image, record.start, record.end).unwrap_or_default());
        }
        for record in self.consts.get(&site).into_iter().flatten() {
            targets.insert(record.target);
        }
        for record in self.beyonds.get(&site).into_iter().flatten() {
            targets.extend(record.target);
        }
        Ok(targets.into_iter().collect())
    }

    /// `(base, kind, stride, bound)` of the site's first table, list, walk or
    /// range record, for the analysis's `Table`; `(site, const, 4, "const")`
    /// when it has none.
    pub fn describe(&self, site: i64) -> (i64, RecordKind, i64, String) {
        if let Some(record) = self.tables.get(&site).and_then(|items| items.first()) {
            return (
                record.base,
                RecordKind::Slots(record.kind),
                record.stride,
                format!("{}@{}", record.bound, hex06(record.cited[0])),
            );
        }
        if let Some(record) = self.lists.get(&site).and_then(|items| items.first()) {
            return (
                record.base,
                RecordKind::Slots(SlotKind::Long),
                record.stride,
                format!("term@{}", hex06(record.cited[0])),
            );
        }
        if let Some(record) = self.walks.get(&site).and_then(|items| items.first()) {
            return (
                record.interp,
                RecordKind::Walk,
                1,
                format!("walk@{}", hex06(record.interp)),
            );
        }
        if let Some(record) = self.ranges.get(&site).and_then(|items| items.first()) {
            return (
                record.start,
                RecordKind::Range,
                2,
                format!("irq@{}", hex06(record.start)),
            );
        }
        (site, RecordKind::Const, 4, "const".to_string())
    }
}

/// Every instruction start from `start` to `end` by linear decoding, or
/// `None` when the decoding meets an illegal instruction or does not land on
/// `end`.
pub fn instruction_starts(image: &Image, start: i64, end: i64) -> Option<Vec<i64>> {
    let mut found = Vec::new();
    let mut addr = start;
    while addr <= end {
        let insn = decode(&image.flat, addr);
        if insn.flow == Flow::Illegal || insn.length == 0 {
            return None;
        }
        found.push(addr);
        addr += insn.length as i64;
    }
    (found.last() == Some(&end)).then_some(found)
}

struct Line<'a> {
    path: &'a str,
    number: usize,
}

impl Line<'_> {
    fn error(&self, message: impl std::fmt::Display) -> Error {
        db_error(format!("{}:{}: {}", self.path, self.number, message))
    }

    fn address(&self, text: &str) -> Result<i64, Error> {
        parse_int(text, 16)
            .map(|value| value.mask())
            .map_err(|_| self.error(format!("invalid address {}", repr_str(text))))
    }

    fn cited(&self, text: &str, prefix: &str) -> Result<Vec<i64>, Error> {
        let Some(rest) = text
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_prefix('@'))
        else {
            return Err(self.error(format!("expected {prefix}@ADDR, got {}", repr_str(text))));
        };
        rest.split(',').map(|part| self.address(part)).collect()
    }

    fn writers(&self, text: &str) -> Result<Vec<(i64, Option<i64>)>, Error> {
        let Some(rest) = text.strip_prefix("writer@") else {
            return Err(self.error(format!("expected writer@ADDR, got {}", repr_str(text))));
        };
        let mut found = Vec::new();
        for part in rest.split(',') {
            let (addr, disp) = part.split_once('+').unwrap_or((part, ""));
            let addr = self.address(addr)?;
            let disp = if disp.is_empty() {
                None
            } else {
                Some(
                    parse_int(disp, 16)
                        .map_err(|error| Error::value(error.message))?
                        .saturating_i64(),
                )
            };
            found.push((addr, disp));
        }
        Ok(found)
    }

    fn roots(&self, text: &str) -> Result<Vec<Root>, Error> {
        let mut roots = Vec::new();
        for part in text.split(',') {
            let fields: Vec<&str> = part.split(':').collect();
            match (RootKind::from_name(fields[0]), fields.len()) {
                (Some(RootKind::Master), 3) => {
                    let addr = self.address(fields[1])?;
                    let count = parse_int(fields[2], 10)
                        .map_err(|error| Error::value(error.message))?
                        .saturating_i64();
                    roots.push(Root {
                        kind: RootKind::Master,
                        addr,
                        count,
                    });
                }
                (Some(kind @ (RootKind::Block | RootKind::Start)), 2) => {
                    roots.push(Root {
                        kind,
                        addr: self.address(fields[1])?,
                        count: 0,
                    });
                }
                _ => {
                    return Err(self.error(format!(
                        "walk root {} is not M:TABLE:N, B:BLOCK or S:START",
                        repr_str(part)
                    )));
                }
            }
        }
        Ok(roots)
    }

    fn decimal(&self, text: &str) -> Result<i64, Error> {
        parse_int(text, 10)
            .map(|value| value.saturating_i64())
            .map_err(|_| self.error("STRIDE and COUNT are decimal"))
    }
}

/// Parses the text of an `indirect_sites.txt`; `path` only names the file in
/// error messages.
///
/// # Errors
///
/// A `DbError` `PATH:LINE: message` for the first malformed line, with the
/// Python's message, or a plain `ValueError` where the Python lets `int()`
/// fail (a writer displacement, a master root count).
pub fn parse(text: &str, path: &str) -> Result<SiteDb, Error> {
    let mut db = SiteDb::new();
    for (index, raw) in splitlines(text).into_iter().enumerate() {
        let number = index + 1;
        let line_info = Line { path, number };
        let mut line = raw.split('#').next().unwrap_or("");
        let mut note = "";
        if let Some((before, after)) = line.split_once(" -- ") {
            line = before;
            note = after;
        }
        let fields = split_whitespace(line);
        if fields.is_empty() {
            continue;
        }
        let record = fields[0];
        let error = |message: &str| line_info.error(message);
        match record {
            "table" => {
                if fields.len() != 7 && fields.len() != 8 {
                    return Err(error(
                        "table needs SITE KIND BASE STRIDE COUNT BOUND [via@ADDR]",
                    ));
                }
                let site = line_info.address(fields[1])?;
                let Some(kind) = SlotKind::from_name(fields[2]) else {
                    return Err(error(&format!(
                        "unknown table kind {}",
                        repr_str(fields[2])
                    )));
                };
                let base = line_info.address(fields[3])?;
                let stride = line_info.decimal(fields[4])?;
                let count = line_info.decimal(fields[5])?;
                if ![2, 4, 6, 8].contains(&stride) || !(1..=4096).contains(&count) {
                    return Err(error("implausible stride or count"));
                }
                let bound_name = fields[6].split('@').next().unwrap_or("");
                let Some(bound) = BoundKind::from_name(bound_name) else {
                    let names: Vec<&str> = BOUND_KINDS.iter().map(|kind| kind.as_str()).collect();
                    return Err(error(&format!(
                        "bound needs a reason ({})",
                        names.join(", ")
                    )));
                };
                let cited = line_info.cited(fields[6], bound_name)?;
                let via = if fields.len() == 8 {
                    Some(line_info.cited(fields[7], "via")?[0])
                } else {
                    None
                };
                db.tables.setdefault(site, Vec::new).push(TableRecord {
                    site,
                    kind,
                    base,
                    stride,
                    count,
                    bound,
                    cited,
                    via,
                    line: number,
                });
            }
            "list" => {
                if fields.len() != 6 && fields.len() != 7 {
                    return Err(error(
                        "list needs SITE BASE STRIDE COUNT term@END [via@ADDR]",
                    ));
                }
                let site = line_info.address(fields[1])?;
                let stride = line_info.decimal(fields[3])?;
                let count = line_info.decimal(fields[4])?;
                let cited = line_info.cited(fields[5], "term")?;
                let via = if fields.len() == 7 {
                    Some(line_info.cited(fields[6], "via")?[0])
                } else {
                    None
                };
                let base = line_info.address(fields[2])?;
                db.lists.setdefault(site, Vec::new).push(ListRecord {
                    site,
                    base,
                    stride,
                    count,
                    cited,
                    via,
                    line: number,
                });
            }
            "walk" => {
                if fields.len() != 5 || !(fields[2] == "call" || fields[2].starts_with("obj:+")) {
                    return Err(error("walk needs SITE call|obj:+DISP interp@SITE ROOTS"));
                }
                let interp = line_info.cited(fields[3], "interp")?[0];
                let site = line_info.address(fields[1])?;
                let roots = line_info.roots(fields[4])?;
                db.walks.setdefault(site, Vec::new).push(WalkRecord {
                    role: fields[2].to_string(),
                    interp,
                    roots,
                    line: number,
                });
            }
            "range" => {
                if fields.len() != 5 {
                    return Err(error("range needs SITE START END irq@ADDR"));
                }
                let site = line_info.address(fields[1])?;
                let start = line_info.address(fields[2])?;
                let end = line_info.address(fields[3])?;
                let irq = line_info.cited(fields[4], "irq")?[0];
                db.ranges.setdefault(site, Vec::new).push(RangeRecord {
                    start,
                    end,
                    irq,
                    line: number,
                });
            }
            "field" => {
                let state = (fields.len() == 4)
                    .then(|| FieldState::from_name(fields[2]))
                    .flatten();
                let Some(state) = state else {
                    return Err(error("field needs SITE closed|hand|open WHERE"));
                };
                let site = line_info.address(fields[1])?;
                db.fields.insert(
                    site,
                    FieldRecord {
                        state,
                        location: fields[3].to_string(),
                        line: number,
                    },
                );
            }
            "const" => {
                if fields.len() != 4 {
                    return Err(error("const needs SITE TARGET writer@ADDR"));
                }
                let site = line_info.address(fields[1])?;
                let target = line_info.address(fields[2])?;
                let writers = line_info.writers(fields[3])?;
                db.consts.setdefault(site, Vec::new).push(ConstRecord {
                    target,
                    writers,
                    line: number,
                });
            }
            "spec" => {
                if fields.len() != 5 {
                    return Err(error("spec needs SITE TARGET RULE from@ADDR"));
                }
                let site = if fields[1] == "-" {
                    None
                } else {
                    Some(line_info.address(fields[1])?)
                };
                let target = line_info.address(fields[2])?;
                let origin = line_info.cited(fields[4], "from")?;
                db.specs.setdefault(site, Vec::new).push(SpecRecord {
                    target,
                    rule: fields[3].to_string(),
                    origin,
                    line: number,
                });
            }
            "open" => {
                if fields.len() < 3 {
                    return Err(error("open needs SITE WHY"));
                }
                let site = line_info.address(fields[1])?;
                db.open.insert(
                    site,
                    OpenRecord {
                        why: fields[2..].join(" "),
                        line: number,
                    },
                );
            }
            "sibling" => {
                if fields.len() != 3 || strip(note).is_empty() {
                    return Err(error("sibling needs SITE OTHER -- WHY"));
                }
                let other = line_info.address(fields[2])?;
                let site = line_info.address(fields[1])?;
                db.siblings.insert(
                    site,
                    SiblingRecord {
                        other,
                        line: number,
                    },
                );
            }
            "beyond" => {
                if fields.len() != 5 {
                    return Err(error(
                        "beyond needs SITE VALUE TARGET|crash writer@ADDR,...|domain@VAR|sibling@OTHER",
                    ));
                }
                let site = line_info.address(fields[1])?;
                let value = parse_int(fields[2], 16)
                    .map_err(|_| error("VALUE is hex"))?
                    .saturating_i64();
                let target = if fields[3] == "crash" {
                    None
                } else {
                    Some(line_info.address(fields[3])?)
                };
                let source_name = fields[4].split('@').next().unwrap_or("");
                let Some(source_kind) = BeyondSource::from_name(source_name) else {
                    return Err(error("beyond source is writer@, domain@ or sibling@"));
                };
                let source = line_info.cited(fields[4], source_name)?;
                db.beyonds.setdefault(site, Vec::new).push(BeyondRecord {
                    value,
                    target,
                    source_kind,
                    source,
                    line: number,
                });
            }
            "domain" => {
                if fields.len() != 3 || strip(note).is_empty() {
                    return Err(error("domain needs VAR LO-HI[,LO-HI] -- WHY"));
                }
                let mut values = BTreeSet::new();
                for part in fields[2].split(',') {
                    let (low, high) = part.split_once('-').unwrap_or((part, ""));
                    let high = if high.is_empty() { low } else { high };
                    let range_error = || error("domain ranges are hex LO-HI");
                    let low = parse_int(low, 16).map_err(|_| range_error())?;
                    let high = parse_int(high, 16).map_err(|_| range_error())?;
                    values.extend(low.saturating_i64()..=high.saturating_i64());
                }
                let site = line_info.address(fields[1])?;
                db.domains.insert(
                    site,
                    DomainRecord {
                        values,
                        line: number,
                    },
                );
            }
            "noise" => {
                if fields.len() < 3 || (fields.len() == 3 && strip(note).is_empty()) {
                    return Err(error("noise needs SITE TARGET WHY"));
                }
                let site = line_info.address(fields[1])?;
                let target = line_info.address(fields[2])?;
                db.noise
                    .setdefault(site, IndexMap::new)
                    .insert(target, number);
            }
            _ => {
                return Err(error(&format!("unknown record {}", repr_str(record))));
            }
        }
        if !note.is_empty() {
            db.notes.insert(number, strip(note).to_string());
        }
    }
    Ok(db)
}

/// Parses the file's text, or returns an empty database when the file is
/// missing (`text` is `None`).
///
/// # Errors
///
/// Those of [`parse`].
pub fn read(text: Option<&str>, path: &str) -> Result<SiteDb, Error> {
    match text {
        None => Ok(SiteDb::new()),
        Some(text) => parse(text, path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    fn parsed(text: &str) -> SiteDb {
        parse(text, "db/indirect_sites.txt").expect("a valid database")
    }

    fn message(text: &str) -> String {
        let error = parse(text, "p").expect_err("an invalid line");
        format!("{error}")
    }

    #[test]
    fn spelled_enums_round_trip_their_names() {
        // Arrange
        let slots = TABLE_KINDS.map(SlotKind::as_str);
        let bounds = BOUND_KINDS.map(BoundKind::as_str);

        // Act
        let slot_back: Vec<Option<SlotKind>> =
            slots.iter().map(|name| SlotKind::from_name(name)).collect();
        let bound_back: Vec<Option<BoundKind>> = bounds
            .iter()
            .map(|name| BoundKind::from_name(name))
            .collect();

        // Assert
        assert_eq!(slots, ["bra", "long", "woff", "uwoff"]);
        assert_eq!(slot_back, TABLE_KINDS.map(Some));
        assert_eq!(bound_back, BOUND_KINDS.map(Some));
        assert_eq!(
            FIELD_STATES.map(FieldState::as_str),
            ["closed", "hand", "open"]
        );
        assert_eq!(RootKind::from_name("M"), Some(RootKind::Master));
        assert_eq!(BeyondSource::Domain.to_string(), "domain");
        assert_eq!(SlotKind::from_name("BRA"), None);
    }

    #[test]
    fn only_limit_and_writers_are_proven() {
        // Arrange
        let kinds = BOUND_KINDS;

        // Act
        let proven: Vec<BoundKind> = kinds.into_iter().filter(|kind| kind.is_proven()).collect();

        // Assert
        assert_eq!(proven, PROVEN_BOUNDS);
    }

    #[test]
    fn record_kinds_map_to_scanner_kinds() {
        // Arrange
        let kinds = [
            RecordKind::Slots(SlotKind::Bra),
            RecordKind::Slots(SlotKind::Woff),
            RecordKind::Slots(SlotKind::Uwoff),
            RecordKind::Slots(SlotKind::Long),
            RecordKind::Walk,
            RecordKind::Range,
            RecordKind::Const,
        ];

        // Act
        let names: Vec<&str> = kinds.iter().map(|kind| kind.as_str()).collect();
        let scanner: Vec<&str> = kinds
            .iter()
            .map(|kind| kind.scanner_kind().as_str())
            .collect();

        // Assert
        assert_eq!(
            names,
            ["bra", "woff", "uwoff", "long", "walk", "range", "const"]
        );
        assert_eq!(
            scanner,
            [
                "branch", "offset", "offset", "long", "walk", "range", "const"
            ]
        );
    }

    #[test]
    fn table_record_reads_every_slot_kind() {
        // Arrange
        let image = build(&[(0x300, vec![0x00, 0x08, 0xFF, 0xFE, 0x00, 0x00, 0x04, 0x00])]);
        let record = |kind, stride, count| TableRecord {
            site: 0x200,
            kind,
            base: 0x300,
            stride,
            count,
            bound: BoundKind::Limit,
            cited: vec![0x1F0],
            via: None,
            line: 1,
        };

        // Act
        let bra = record(SlotKind::Bra, 4, 2).targets(&image);
        let woff = record(SlotKind::Woff, 2, 2).targets(&image);
        let uwoff = record(SlotKind::Uwoff, 2, 2).targets(&image);
        let long = record(SlotKind::Long, 4, 2).targets(&image);

        // Assert
        assert_eq!(record(SlotKind::Bra, 4, 2).slots(), [0x300, 0x304]);
        assert_eq!(bra, Ok(vec![0x300, 0x304]));
        assert_eq!(woff, Ok(vec![0x308, 0x2FE]));
        assert_eq!(uwoff, Ok(vec![0x308, 0x102FE]));
        assert_eq!(long, Ok(vec![0x08FFFE, 0x400]));
    }

    #[test]
    fn table_record_outside_the_image_is_a_type_error() {
        // Arrange
        let image = build(&[]);
        let record = TableRecord {
            site: 0x200,
            kind: SlotKind::Uwoff,
            base: 0x2000,
            stride: 2,
            count: 1,
            bound: BoundKind::Next,
            cited: vec![0],
            via: None,
            line: 1,
        };

        // Act
        let error = record.targets(&image).expect_err("outside the image");

        // Assert
        assert_eq!(error.kind, ErrorKind::TypeError);
        assert_eq!(
            error.message,
            "unsupported operand type(s) for +: 'int' and 'NoneType'"
        );
    }

    #[test]
    fn list_record_reads_first_longs() {
        // Arrange
        let image = build(&[(0x300, concat(&[&long(0x0100_0400), &long(0), &long(0x500)]))]);
        let record = ListRecord {
            site: 0x200,
            base: 0x300,
            stride: 8,
            count: 2,
            cited: vec![0x310],
            via: None,
            line: 1,
        };

        // Act
        let targets = record.targets(&image);

        // Assert
        assert_eq!(targets, Ok(vec![0x400, 0x500]));
    }

    #[test]
    fn parse_reads_every_record_kind() {
        // Arrange
        let text = "\
table 200 bra 300 4 2 limit@1F0 via@1F8 -- a note
list 204 400 8 3 term@418
walk 208 call interp@1000 M:1300:2,B:1200,S:1100
range 20C 100 104 irq@110
field 210 open abs:FF0000
const 214 400 writer@1E0,1E4+10
spec - 500 one-past-end from@300
spec 218 504 rule from@304
open 21C unknown writers
sibling 220 200 -- same index
beyond 224 5 crash domain@FF0010
domain FF0010 0-2,5 -- values
noise 228 100 vblank
# a comment line
";

        // Act
        let db = parsed(text);

        // Assert
        let table = &db.tables.get(&0x200).expect("a table")[0];
        assert_eq!(
            (table.kind, table.bound, table.via),
            (SlotKind::Bra, BoundKind::Limit, Some(0x1F8))
        );
        assert_eq!(db.lists.get(&0x204).expect("a list")[0].cited, [0x418]);
        let walk = &db.walks.get(&0x208).expect("a walk")[0];
        assert_eq!(
            walk.roots[0],
            Root {
                kind: RootKind::Master,
                addr: 0x1300,
                count: 2
            }
        );
        assert_eq!(walk.roots[2].kind, RootKind::Start);
        assert_eq!(db.ranges.get(&0x20C).expect("a range")[0].irq, 0x110);
        assert!(db.is_open(0x210));
        assert_eq!(
            db.consts.get(&0x214).expect("a const")[0].writers,
            [(0x1E0, None), (0x1E4, Some(0x10))]
        );
        assert_eq!(db.specs.get(&None).expect("a spec")[0].target, 0x500);
        assert!(db.is_open(0x21C));
        assert_eq!(
            db.siblings.get(&0x220).map(|record| record.other),
            Some(0x200)
        );
        let beyond = &db.beyonds.get(&0x224).expect("a beyond")[0];
        assert_eq!(
            (beyond.target, beyond.source_kind),
            (None, BeyondSource::Domain)
        );
        let values: Vec<i64> = db
            .domains
            .get(&0xFF0010)
            .expect("a domain")
            .values
            .iter()
            .copied()
            .collect();
        assert_eq!(values, [0, 1, 2, 5]);
        assert_eq!(
            db.noise.get(&0x228).and_then(|targets| targets.get(&0x100)),
            Some(&13)
        );
        assert_eq!(db.notes.get(&1).map(String::as_str), Some("a note"));
    }

    #[test]
    fn parse_reports_the_python_messages() {
        // Arrange
        let cases = [
            (
                "table 200 jmp 300 4 2 limit@1",
                "p:1: unknown table kind 'jmp'",
            ),
            (
                "table 200 bra 300 3 2 limit@1",
                "p:1: implausible stride or count",
            ),
            (
                "table 200 bra 300 x 2 limit@1",
                "p:1: STRIDE and COUNT are decimal",
            ),
            (
                "table 2G0 bra 300 4 2 limit@1",
                "p:1: invalid address '2G0'",
            ),
            (
                "list 200 300 4 1 end@1",
                "p:1: expected term@ADDR, got 'end@1'",
            ),
            (
                "walk 200 call interp@1 X:1",
                "p:1: walk root 'X:1' is not M:TABLE:N, B:BLOCK or S:START",
            ),
            (
                "field 200 shut abs:1",
                "p:1: field needs SITE closed|hand|open WHERE",
            ),
            ("field 200", "p:1: field needs SITE closed|hand|open WHERE"),
            ("sibling 200 204", "p:1: sibling needs SITE OTHER -- WHY"),
            (
                "beyond 200 1 crash peer@1",
                "p:1: beyond source is writer@, domain@ or sibling@",
            ),
            (
                "domain FF0000 0-Z -- why",
                "p:1: domain ranges are hex LO-HI",
            ),
            ("noise 200 100", "p:1: noise needs SITE TARGET WHY"),
            ("bogus 1", "p:1: unknown record 'bogus'"),
        ];

        // Act
        let messages: Vec<String> = cases.iter().map(|(text, _)| message(text)).collect();

        // Assert
        for ((_, expected), actual) in cases.iter().zip(&messages) {
            assert_eq!(actual, &format!("DbError: {expected}"));
        }
        assert!(
            message("table 200 bra 300 4 2 nope@1")
                .starts_with("DbError: p:1: bound needs a reason (limit, writers,")
        );
    }

    #[test]
    fn parse_reports_the_first_error_in_python_order() {
        // Arrange
        let sibling = "sibling ZZ YY -- why";
        let walk = "walk QQ call interp@ZZ S:1";

        // Act
        let sibling_error = message(sibling);
        let walk_error = message(walk);

        // Assert
        assert_eq!(sibling_error, "DbError: p:1: invalid address 'YY'");
        assert_eq!(walk_error, "DbError: p:1: invalid address 'ZZ'");
    }

    #[test]
    fn writer_displacement_failure_is_a_plain_value_error() {
        // Arrange
        let text = "const 200 400 writer@1E0+ZZ";

        // Act
        let error = parse(text, "p").expect_err("a bad displacement");

        // Assert
        assert_eq!(error.kind, ErrorKind::ValueError);
        assert_eq!(
            error.message,
            "invalid literal for int() with base 16: 'ZZ'"
        );
    }

    #[test]
    fn site_queries_follow_the_records() {
        // Arrange
        let db = parsed(
            "table 300 woff 400 2 1 next@402\nrange 200 100 102 irq@1\nfield 210 hand obj:+10\n\
             spec 204 600 r from@1\nspec 208 500 r from@1\n",
        );

        // Act
        let all = db.all_sites();
        let records = db.record_sites();
        let specs = db.spec_targets();

        // Assert
        assert_eq!(
            all,
            [
                Some(0x200),
                Some(0x204),
                Some(0x208),
                Some(0x210),
                Some(0x300)
            ]
        );
        assert_eq!(records, [0x200, 0x300]);
        assert_eq!(specs, [0x500, 0x600]);
        assert!(!db.is_open(0x210));
        assert_eq!(SiteDb::new(), SiteDb::default());
    }

    #[test]
    fn describe_uses_the_first_record_kind() {
        // Arrange
        let db = parsed(
            "table 200 uwoff 400 2 3 limit@1F0\nlist 204 500 8 2 term@510\n\
             walk 208 call interp@1000 S:1100\nrange 20C 100 104 irq@120\n",
        );

        // Act
        let described: Vec<(i64, RecordKind, i64, String)> = [0x200, 0x204, 0x208, 0x20C, 0x210]
            .map(|site| db.describe(site))
            .to_vec();

        // Assert
        assert_eq!(
            described[0],
            (
                0x400,
                RecordKind::Slots(SlotKind::Uwoff),
                2,
                "limit@0001F0".to_string()
            )
        );
        assert_eq!(
            described[1],
            (
                0x500,
                RecordKind::Slots(SlotKind::Long),
                8,
                "term@000510".to_string()
            )
        );
        assert_eq!(
            described[2],
            (0x1000, RecordKind::Walk, 1, "walk@001000".to_string())
        );
        assert_eq!(
            described[3],
            (0x100, RecordKind::Range, 2, "irq@000100".to_string())
        );
        assert_eq!(
            described[4],
            (0x210, RecordKind::Const, 4, "const".to_string())
        );
    }

    #[test]
    fn instruction_starts_must_land_on_the_end() {
        // Arrange
        let image = build(&[(0x200, concat(&[&NOP, &jsr(0x400), &RTS]))]);

        // Act
        let exact = instruction_starts(&image, 0x200, 0x208);
        let missed = instruction_starts(&image, 0x200, 0x204);

        // Assert
        assert_eq!(exact, Some(vec![0x200, 0x202, 0x208]));
        assert_eq!(missed, None);
    }

    #[test]
    fn reasoned_targets_merge_every_record() {
        // Arrange
        let image = build(&[
            (0x200, concat(&[&NOP, &RTS])),
            (0x300, concat(&[&long(0x600)])),
        ]);
        let db = parsed(
            "table 280 bra 400 4 2 limit@1\nlist 280 300 4 1 term@304\nrange 280 200 202 irq@1\n\
             const 280 700 writer@1\nbeyond 280 9 800 writer@1\n",
        );

        // Act
        let targets = db.reasoned_targets(0x280, &image);

        // Assert
        assert_eq!(
            targets,
            Ok(vec![0x200, 0x202, 0x400, 0x404, 0x600, 0x700, 0x800])
        );
    }

    #[test]
    fn read_of_a_missing_file_is_empty() {
        // Arrange
        let missing = None;

        // Act
        let db = read(missing, "p");

        // Assert
        assert_eq!(db, Ok(SiteDb::new()));
    }
}
