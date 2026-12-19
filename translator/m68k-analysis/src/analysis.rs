//! Static control-flow analysis of a 68000 image, a port of
//! `tools/m68k/analysis.py`: discovery of every reachable instruction from the
//! vectors and the database, function bodies, jump-table recovery to a joint
//! fixed point, speculative entries, and `analysis.json`.
//!
//! Every container keeps the Python's iteration order, so the JSON written
//! is byte for byte the Python's.

use std::collections::BTreeSet;

use m68k_core::{ADDRESS_SPACE, Flow, Image, Insn, Op, decode, format_insn, mask};

use crate::error::{Error, ErrorKind};
use crate::indirect_db::{self, RecordKind, SiteDb};
use crate::json::{self, Json};
use crate::jumptables::{self, Idiom, Table, TableKind};
use crate::ordered::IndexMap;
use crate::python::{hex06, parse_int, split_whitespace, split_whitespace_once, splitlines, strip};

/// The scanner's kind for a database record kind (`SCANNER_KINDS`): `bra`
/// is `branch`, `woff` and `uwoff` are `offset`, the rest keep their name.
pub fn scanner_kind(kind: RecordKind) -> TableKind {
    kind.scanner_kind()
}

/// One function: an entry and every instruction reachable from it without
/// passing another entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    /// Entry address.
    pub entry: i64,
    /// The name from `names.json` (any JSON value), or `fn_XXXXXX`.
    pub name: Json,
    /// Decoded instructions by address; sorted once finalized. Empty for a
    /// function loaded without an image.
    pub insns: IndexMap<i64, Insn>,
    /// Instruction lengths by address, in the order of `insns`.
    pub insn_lengths: IndexMap<i64, i64>,
    /// Entries the body jumps or falls into; sorted and unique once finalized.
    pub tail_calls: Vec<i64>,
    /// Entries the body calls; sorted and unique once finalized.
    pub calls: Vec<i64>,
}

fn sorted_unique(values: &[i64]) -> Vec<i64> {
    let set: BTreeSet<i64> = values.iter().copied().collect();
    set.into_iter().collect()
}

impl Function {
    /// An empty function.
    pub fn new(entry: i64, name: Json) -> Function {
        Function {
            entry,
            name,
            insns: IndexMap::new(),
            insn_lengths: IndexMap::new(),
            tail_calls: Vec::new(),
            calls: Vec::new(),
        }
    }

    /// Adds `insn` to the body; a second instruction at the same address
    /// replaces the first in place.
    pub fn add(&mut self, insn: Insn) {
        self.insns.insert(insn.addr, insn);
    }

    /// Sorts the body, records the lengths, and sorts and dedupes the calls
    /// and tail calls.
    pub fn finalize(&mut self) {
        let insns = std::mem::take(&mut self.insns);
        let mut sorted: Vec<(i64, Insn)> = insns
            .iter()
            .map(|(&addr, insn)| (addr, insn.clone()))
            .collect();
        sorted.sort_by_key(|(addr, _)| *addr);
        self.insns = sorted.into_iter().collect();
        self.insn_lengths = self
            .insns
            .iter()
            .map(|(&addr, insn)| (addr, insn.length as i64))
            .collect();
        self.tail_calls = sorted_unique(&self.tail_calls);
        self.calls = sorted_unique(&self.calls);
    }

    /// The name as text: a string name itself, any other JSON value dumped.
    pub fn name_text(&self) -> String {
        match &self.name {
            Json::Str(text) => text.clone(),
            other => other.dumps(),
        }
    }

    /// The function as `analysis.json` writes it.
    pub fn to_json(&self) -> Json {
        Json::object(vec![
            ("entry", Json::int(self.entry)),
            ("name", self.name.clone()),
            (
                "insns",
                Json::Array(
                    self.insn_lengths
                        .iter()
                        .map(|(&addr, &length)| Json::ints([addr, length]))
                        .collect(),
                ),
            ),
            ("tail_calls", Json::ints(self.tail_calls.iter().copied())),
            ("calls", Json::ints(self.calls.iter().copied())),
        ])
    }
}

/// The analysis database's files, given as text so the library reads no files;
/// `None` is a missing file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Db {
    /// The database directory; only names files in error messages.
    pub dir: String,
    /// `entries.txt`.
    pub entries: Option<String>,
    /// `indirect.txt`.
    pub indirect: Option<String>,
    /// `indirect_sites.txt`.
    pub indirect_sites: Option<String>,
    /// `names.json`.
    pub names: Option<String>,
}

/// The file names a [`Db`] holds, in field order.
pub const DB_FILES: [&str; 4] = [
    "entries.txt",
    "indirect.txt",
    "indirect_sites.txt",
    "names.json",
];

/// `os.path.join(directory, name)` for POSIX paths.
pub fn join_path(directory: &str, name: &str) -> String {
    if name.starts_with('/') {
        name.to_string()
    } else if directory.is_empty() || directory.ends_with('/') {
        format!("{directory}{name}")
    } else {
        format!("{directory}/{name}")
    }
}

impl Db {
    /// The path of the database file `name`, as the Python's messages give it.
    pub fn path(&self, name: &str) -> String {
        join_path(&self.dir, name)
    }
}

/// The analysis of one image: the Python `Analysis` object, every field
/// public under the Python's name (`_entry_set` is `entry_set`).
#[derive(Clone)]
pub struct Analysis {
    /// The analysed image.
    pub image: Image,
    /// Every function by entry, in the order built (not sorted: later rounds
    /// and speculative entries append).
    pub functions: IndexMap<i64, Function>,
    /// Every entry, sorted.
    pub entries: Vec<i64>,
    /// `names.json` names keyed by the exact decimal value of each hex key,
    /// so keys beyond 64 bits stay distinct as Python's ints do.
    pub names: IndexMap<String, Json>,
    /// `entries.txt`: entry to the rest of its line.
    pub db_entries: IndexMap<i64, String>,
    /// `indirect.txt`: source to `(kind, target)` edges in file order.
    pub indirect: IndexMap<i64, Vec<(String, i64)>>,
    /// One byte per address: 0 unknown, 1 instruction start, 2 inside one.
    pub code_map: Vec<u8>,
    /// Every instruction start marked.
    pub instruction_starts: BTreeSet<i64>,
    /// Instructions in more than one function, with their function count.
    pub duplicated: IndexMap<i64, i64>,
    /// `(instruction, target)` transfers out of the image; the instruction
    /// is `None` after `load`.
    pub external_targets: IndexMap<(i64, i64), Option<Insn>>,
    /// Illegal instructions reached.
    pub illegal_reached: BTreeSet<i64>,
    /// Instructions overlapping a marked one: address to `(length, conflict)`.
    pub overlaps: IndexMap<i64, (i64, i64)>,
    /// Indirect jumps with no known target.
    pub unresolved_indirect_sites: IndexMap<i64, Insn>,
    /// Every target of a recovered table so far.
    pub static_targets: BTreeSet<i64>,
    /// Recovered and database tables by site.
    pub jump_tables: IndexMap<i64, Table>,
    /// The scanner's class of every indirect site.
    pub indirect_classes: IndexMap<i64, Idiom>,
    /// `indirect_sites.txt`.
    pub site_db: SiteDb,
    /// Functions added from speculative targets.
    pub speculative_entries: BTreeSet<i64>,
    /// `entries` as a set, for lookups.
    pub entry_set: BTreeSet<i64>,
}

// A derived Debug would print the 16 MiB code map.
impl std::fmt::Debug for Analysis {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Analysis")
            .field("segments", &self.image.segments.len())
            .field("functions", &self.functions.len())
            .field("entries", &self.entries.len())
            .field("instruction_starts", &self.instruction_starts.len())
            .field("jump_tables", &self.jump_tables.len())
            .finish_non_exhaustive()
    }
}

type Stack = Vec<i64>;

fn count_duplicates<'a>(addresses: impl Iterator<Item = &'a i64>) -> IndexMap<i64, i64> {
    let mut counts: IndexMap<i64, i64> = IndexMap::new();
    for &addr in addresses {
        *counts.setdefault(addr, || 0) += 1;
    }
    counts
        .iter()
        .filter(|&(_, &count)| count > 1)
        .map(|(&addr, &count)| (addr, count))
        .collect()
}

impl Analysis {
    /// An analysis of `image` with nothing discovered yet.
    pub fn new(image: Image) -> Analysis {
        Analysis {
            image,
            functions: IndexMap::new(),
            entries: Vec::new(),
            names: IndexMap::new(),
            db_entries: IndexMap::new(),
            indirect: IndexMap::new(),
            code_map: vec![0; ADDRESS_SPACE as usize],
            instruction_starts: BTreeSet::new(),
            duplicated: IndexMap::new(),
            external_targets: IndexMap::new(),
            illegal_reached: BTreeSet::new(),
            overlaps: IndexMap::new(),
            unresolved_indirect_sites: IndexMap::new(),
            static_targets: BTreeSet::new(),
            jump_tables: IndexMap::new(),
            indirect_classes: IndexMap::new(),
            site_db: SiteDb::new(),
            speculative_entries: BTreeSet::new(),
            entry_set: BTreeSet::new(),
        }
    }

    /// Loads the database files; `None` analyses without a database.
    ///
    /// # Errors
    ///
    /// The first error of [`read_entries`], [`read_edges`], [`read_names`] or
    /// [`indirect_db::read`], in that order.
    pub fn read_db(&mut self, db: Option<&Db>) -> Result<(), Error> {
        let Some(db) = db else {
            return Ok(());
        };
        self.db_entries = read_entries(db.entries.as_deref(), &db.path("entries.txt"))?;
        self.indirect = read_edges(db.indirect.as_deref(), &db.path("indirect.txt"))?;
        self.names = read_names(db.names.as_deref())?;
        self.site_db = indirect_db::read(
            db.indirect_sites.as_deref(),
            &db.path(indirect_db::FILE_NAME),
        )?;
        Ok(())
    }

    /// The name of the function at `entry`: its `names.json` value, or
    /// `fn_XXXXXX`.
    pub fn name_for(&self, entry: i64) -> Json {
        match self.names.get(&entry.to_string()) {
            Some(name) => name.clone(),
            None => Json::Str(format!("fn_{}", hex06(entry))),
        }
    }

    /// Whether `addr` is a discovered entry.
    pub fn is_entry(&self, addr: i64) -> bool {
        self.entry_set.contains(&addr)
    }

    /// The instruction decoded at `addr`.
    pub fn insn_at(&self, addr: i64) -> Insn {
        decode(&self.image.flat, addr)
    }

    /// Marks `insn`'s bytes in `code_map`, or records an overlap when they
    /// conflict with an instruction already marked.
    pub fn mark(&mut self, insn: &Insn) {
        let addr = insn.addr;
        let length = insn.length as i64;
        if self.code_map[addr as usize] == 1 {
            self.instruction_starts.insert(addr);
            return;
        }
        let mut conflict = None;
        for offset in 0..length {
            let position = addr + offset;
            if position >= ADDRESS_SPACE as i64 {
                break;
            }
            let existing = self.code_map[position as usize];
            if existing != 0 && !(offset == 0 && existing == 1) {
                conflict = Some(self.owner_start(position));
                break;
            }
        }
        match conflict {
            None => {
                for offset in 0..length {
                    let position = addr + offset;
                    if position >= ADDRESS_SPACE as i64 {
                        break;
                    }
                    if self.code_map[position as usize] == 0 {
                        self.code_map[position as usize] = if offset == 0 { 1 } else { 2 };
                    }
                }
            }
            Some(conflict) => {
                if !self.overlaps.contains_key(&addr) {
                    self.overlaps.insert(addr, (length, conflict));
                }
            }
        }
        self.instruction_starts.insert(addr);
    }

    fn owner_start(&self, mut position: i64) -> i64 {
        while position > 0 && self.code_map[position as usize] != 1 {
            position -= 1;
        }
        position
    }

    fn initial_entries(&self) -> BTreeSet<i64> {
        let mut entries = BTreeSet::new();
        for offset in std::iter::once(4).chain((8..0x100).step_by(4)) {
            let Some(value) = self.image.read_long(offset) else {
                continue;
            };
            let addr = mask(value as i64) as i64;
            if addr % 2 == 0 && self.image.contains(addr) {
                entries.insert(addr);
            }
        }
        entries.extend(self.db_entries.keys().copied());
        entries.extend(self.static_targets.iter().copied());
        for items in self.site_db.consts.values() {
            for item in items {
                if item.target % 2 == 0 && self.image.contains(item.target) {
                    entries.insert(item.target);
                }
            }
        }
        for edges in self.indirect.values() {
            for (kind, target) in edges {
                if kind == "j" || kind == "c" {
                    let addr = mask(*target) as i64;
                    if addr % 2 == 0 && self.image.contains(addr) {
                        entries.insert(addr);
                    }
                }
            }
        }
        entries
    }

    fn indirect_edges(&self, addr: i64) -> &[(String, i64)] {
        self.indirect.get(&addr).map_or(&[], Vec::as_slice)
    }

    /// Finds every entry: the vectors, the database entries, table and const
    /// targets, call targets, and branch targets in another segment.
    pub fn discover(&mut self) {
        let mut entries = self.initial_entries();
        let mut stack: Stack = entries.iter().rev().copied().collect();
        let mut visited = BTreeSet::new();
        while let Some(addr) = stack.pop() {
            if visited.contains(&addr) {
                continue;
            }
            if !self.image.contains(addr) {
                continue;
            }
            visited.insert(addr);
            let insn = self.insn_at(addr);
            self.mark(&insn);
            let next = addr + insn.length as i64;
            match insn.flow {
                Flow::Next => self.discover_next(&mut stack, &mut entries, addr, next),
                Flow::Cond => {
                    self.discover_next(&mut stack, &mut entries, addr, next);
                    let target = mask(insn.target.expect("a branch has a target")) as i64;
                    self.discover_next(&mut stack, &mut entries, addr, target);
                }
                Flow::Jump => {
                    let target = mask(insn.target.expect("a jump has a target")) as i64;
                    self.discover_next(&mut stack, &mut entries, addr, target);
                }
                Flow::Call => {
                    let target = mask(insn.target.expect("a call has a target")) as i64;
                    self.discover_call(&mut stack, &mut entries, target);
                    self.discover_next(&mut stack, &mut entries, addr, next);
                }
                Flow::Callind => {
                    let targets: Vec<i64> = self
                        .indirect_edges(addr)
                        .iter()
                        .filter(|(kind, _)| kind == "c")
                        .map(|&(_, target)| target)
                        .collect();
                    for target in targets {
                        self.discover_call(&mut stack, &mut entries, mask(target) as i64);
                    }
                    self.discover_next(&mut stack, &mut entries, addr, next);
                }
                Flow::Jumpind => {
                    let targets: Vec<i64> = self
                        .indirect_edges(addr)
                        .iter()
                        .filter(|(kind, _)| kind == "j")
                        .map(|&(_, target)| target)
                        .collect();
                    for target in targets {
                        self.discover_call(&mut stack, &mut entries, mask(target) as i64);
                    }
                }
                Flow::Illegal => {
                    self.illegal_reached.insert(addr);
                }
                Flow::Ret | Flow::Rte | Flow::Trap | Flow::Stop => {}
            }
        }
        self.entries = entries.into_iter().collect();
        self.entry_set = self.entries.iter().copied().collect();
    }

    /// Whether `target` lies in a segment other than `source`'s.
    pub fn crosses_segment(&self, source: i64, target: i64) -> bool {
        let target = mask(target) as i64;
        match self.image.segment_index_of(target) {
            None => false,
            Some(target_segment) => Some(target_segment) != self.image.segment_index_of(source),
        }
    }

    fn discover_next(
        &self,
        stack: &mut Stack,
        entries: &mut BTreeSet<i64>,
        source: i64,
        addr: i64,
    ) {
        let addr = mask(addr) as i64;
        if addr % 2 != 0 || !self.image.contains(addr) {
            return;
        }
        if self.crosses_segment(source, addr) {
            entries.insert(addr);
        }
        stack.push(addr);
    }

    fn discover_call(&self, stack: &mut Stack, entries: &mut BTreeSet<i64>, addr: i64) {
        if addr % 2 != 0 || !self.image.contains(addr) {
            return;
        }
        entries.insert(addr);
        stack.push(addr);
    }

    /// The sorted targets of the indirect site `addr`: its edges of `kind`
    /// (`j` or `c`), its const targets and its table's targets
    /// (`_indirect_targets`).
    pub fn indirect_targets(&self, addr: i64, kind: &str) -> Vec<i64> {
        let mut targets: BTreeSet<i64> = self
            .indirect_edges(addr)
            .iter()
            .filter(|(edge, _)| edge == kind)
            .map(|&(_, target)| mask(target) as i64)
            .collect();
        if let Some(items) = self.site_db.consts.get(&addr) {
            targets.extend(items.iter().map(|item| item.target));
        }
        if let Some(table) = self.jump_tables.get(&addr) {
            targets.extend(table.targets.iter().copied());
        }
        targets.into_iter().collect()
    }

    /// Scans every indirect site's table and adds the database's reasoned
    /// tables.
    ///
    /// Returns how many targets were not already entries, so the caller can
    /// run discovery and the table scan to a joint fixed point.
    ///
    /// # Errors
    ///
    /// The errors of [`SiteDb::reasoned_targets`] and of reading table slots.
    pub fn recover_tables(&mut self) -> Result<usize, Error> {
        let (mut tables, classes) = jumptables::scan(self);
        for site in self.site_db.record_sites() {
            let mut targets = self.site_db.reasoned_targets(site, &self.image)?;
            if let Some(items) = self.site_db.specs.get(&Some(site)) {
                targets.extend(
                    items
                        .iter()
                        .map(|item| item.target)
                        .filter(|target| self.entry_set.contains(target)),
                );
            }
            if self.site_db.is_open(site) {
                targets.extend(
                    self.indirect_edges(site)
                        .iter()
                        .map(|&(_, target)| mask(target) as i64),
                );
            }
            let (base, kind, stride, bound) = self.site_db.describe(site);
            // Readers of analysis.json count a table's entries as
            // len(targets) and know only the scanner's kind names.
            let mut slotted = Vec::new();
            for record in self.site_db.tables.get(&site).into_iter().flatten() {
                slotted.extend(record.targets(&self.image)?);
            }
            let slotted_set: BTreeSet<i64> = slotted.iter().copied().collect();
            let rest: BTreeSet<i64> = targets
                .into_iter()
                .filter(|target| !slotted_set.contains(target))
                .collect();
            slotted.extend(rest);
            tables.insert(
                site,
                Table {
                    site,
                    base,
                    kind: scanner_kind(kind),
                    idiom: Idiom::Db,
                    stride,
                    targets: slotted,
                    bound,
                },
            );
        }
        self.jump_tables = tables;
        self.indirect_classes = classes;
        let mut known: BTreeSet<i64> = self.entries.iter().copied().collect();
        known.extend(self.static_targets.iter().copied());
        let mut added = 0;
        for table in self.jump_tables.values() {
            for &target in &table.targets {
                if known.insert(target) {
                    added += 1;
                }
                self.static_targets.insert(target);
            }
        }
        Ok(added)
    }

    /// Builds a function for every entry, replacing those of earlier rounds
    /// in place.
    pub fn build_functions(&mut self) {
        self.unresolved_indirect_sites.clear();
        for entry in self.entries.clone() {
            let mut function = Function::new(entry, self.name_for(entry));
            self.walk_body(&mut function);
            function.finalize();
            self.functions.insert(entry, function);
        }
        self.update_duplicated();
    }

    fn update_duplicated(&mut self) {
        self.duplicated = count_duplicates(
            self.functions
                .values()
                .flat_map(|function| function.insns.keys()),
        );
    }

    /// Adds every instruction reachable from `function`'s entry without
    /// passing another entry, recording calls, tail calls, external targets
    /// and unresolved indirect jumps.
    pub fn walk_body(&mut self, function: &mut Function) {
        let entry = function.entry;
        let mut stack = vec![entry];
        let mut seen = BTreeSet::new();
        while let Some(addr) = stack.pop() {
            if seen.contains(&addr) {
                continue;
            }
            if addr != entry && self.entry_set.contains(&addr) {
                function.tail_calls.push(addr);
                continue;
            }
            if !self.image.contains(addr) {
                continue;
            }
            seen.insert(addr);
            let insn = self.insn_at(addr);
            self.mark(&insn);
            function.add(insn.clone());
            let next = addr + insn.length as i64;
            match insn.flow {
                Flow::Next => self.follow(&insn, &mut stack, next),
                Flow::Cond => {
                    self.follow(&insn, &mut stack, next);
                    let target = mask(insn.target.expect("a branch has a target")) as i64;
                    self.follow(&insn, &mut stack, target);
                }
                Flow::Jump => {
                    let target = mask(insn.target.expect("a jump has a target")) as i64;
                    self.follow(&insn, &mut stack, target);
                }
                Flow::Call => {
                    let target = mask(insn.target.expect("a call has a target")) as i64;
                    self.call(function, &insn, target);
                    self.follow(&insn, &mut stack, next);
                }
                Flow::Callind => {
                    for target in self.indirect_targets(addr, "c") {
                        self.call(function, &insn, mask(target) as i64);
                    }
                    self.follow(&insn, &mut stack, next);
                }
                Flow::Jumpind => {
                    let targets = self.indirect_targets(addr, "j");
                    if targets.is_empty() {
                        self.unresolved_indirect_sites.insert(addr, insn.clone());
                    }
                    for target in targets {
                        if self.image.contains(target) {
                            function.tail_calls.push(target);
                        } else {
                            self.record_external(&insn, target);
                        }
                    }
                }
                Flow::Illegal => {
                    self.illegal_reached.insert(addr);
                }
                Flow::Ret | Flow::Rte | Flow::Trap | Flow::Stop => {}
            }
        }
    }

    fn follow(&mut self, insn: &Insn, stack: &mut Stack, target: i64) {
        let target = mask(target) as i64;
        if target % 2 != 0 || !self.image.contains(target) {
            self.record_external(insn, target);
            return;
        }
        stack.push(target);
    }

    fn call(&mut self, function: &mut Function, insn: &Insn, target: i64) {
        let target = mask(target) as i64;
        if target % 2 != 0 || !self.image.contains(target) {
            self.record_external(insn, target);
            return;
        }
        function.calls.push(target);
    }

    fn record_external(&mut self, insn: &Insn, target: i64) {
        self.external_targets
            .insert((insn.addr, target), Some(insn.clone()));
    }

    /// Builds functions for the database's speculative targets and every
    /// function they call, without making them body boundaries of others.
    pub fn add_speculative_entries(&mut self) {
        let mut pending: Vec<i64> = self
            .site_db
            .spec_targets()
            .into_iter()
            .filter(|target| !self.entry_set.contains(target) && self.image.contains(*target))
            .collect();
        while let Some(entry) = pending.pop() {
            if self.functions.contains_key(&entry) {
                continue;
            }
            let mut function = Function::new(entry, self.name_for(entry));
            self.walk_body(&mut function);
            function.finalize();
            let calls = function.calls.clone();
            self.functions.insert(entry, function);
            self.speculative_entries.insert(entry);
            for target in calls {
                if !self.functions.contains_key(&target) && self.image.contains(target) {
                    pending.push(target);
                }
            }
        }
        let mut entries: BTreeSet<i64> = self.entries.iter().copied().collect();
        entries.extend(self.speculative_entries.iter().copied());
        self.entries = entries.into_iter().collect();
        self.update_duplicated();
    }

    /// Number of instructions in more than one function.
    pub fn duplicated_instruction_count(&self) -> usize {
        self.duplicated.len()
    }

    /// The analysis as `analysis.json` holds it.
    pub fn to_json(&self) -> Json {
        let segments = self
            .image
            .segments
            .iter()
            .map(|segment| {
                Json::object(vec![
                    ("base", Json::int(segment.base as i64)),
                    ("size", Json::int(segment.len() as i64)),
                    ("name", Json::str(&segment.name)),
                ])
            })
            .collect();
        let mut external: Vec<(i64, i64)> = self.external_targets.keys().copied().collect();
        external.sort_unstable();
        let problems = Json::object(vec![
            (
                "external_targets",
                Json::Array(
                    external
                        .into_iter()
                        .map(|(addr, target)| Json::ints([addr, target]))
                        .collect(),
                ),
            ),
            (
                "illegal_reached",
                Json::ints(self.illegal_reached.iter().copied()),
            ),
            (
                "overlaps",
                Json::Array(
                    self.overlaps
                        .sorted_iter()
                        .map(|(&addr, &(length, conflict))| Json::ints([addr, length, conflict]))
                        .collect(),
                ),
            ),
            (
                "unresolved_indirect_sites",
                Json::Array(
                    self.unresolved_indirect_sites
                        .sorted_iter()
                        .map(|(&addr, insn)| {
                            Json::Array(vec![Json::int(addr), Json::str(insn.op.name())])
                        })
                        .collect(),
                ),
            ),
        ]);
        Json::object(vec![
            ("segments", Json::Array(segments)),
            ("entries", Json::ints(self.entries.iter().copied())),
            (
                "functions",
                Json::Array(self.functions.values().map(Function::to_json).collect()),
            ),
            ("problems", problems),
            (
                "jump_tables",
                Json::Array(
                    self.jump_tables
                        .sorted_iter()
                        .map(|(_, table)| table.to_json())
                        .collect(),
                ),
            ),
            (
                "stats",
                Json::object(vec![
                    ("functions", Json::int(self.functions.len() as i64)),
                    (
                        "instructions",
                        Json::int(self.instruction_starts.len() as i64),
                    ),
                    (
                        "duplicated_instructions",
                        Json::int(self.duplicated_instruction_count() as i64),
                    ),
                ]),
            ),
        ])
    }

    /// The text `save` writes: the compact JSON and a newline.
    pub fn save_text(&self) -> String {
        self.to_json().dumps() + "\n"
    }

    /// Reads an `analysis.json` text; with `image`, decodes and marks every
    /// listed instruction too.
    ///
    /// # Errors
    ///
    /// The `JSONDecodeError` of a malformed text, a `KeyError` for a function
    /// without `entry` or `name`, and a `TypeError` for a field of the wrong
    /// shape (where Python would fail in various ways).
    pub fn load(text: &str, image: Option<Image>) -> Result<Analysis, Error> {
        let data = json::loads(text)?;
        let has_image = image.is_some();
        let mut result = Analysis::new(image.unwrap_or_default());
        let malformed = |what: &str| Error::type_error(format!("analysis.json: malformed {what}"));
        let ints = |value: &Json, what: &str| -> Result<Vec<i64>, Error> {
            value
                .as_array()
                .ok_or_else(|| malformed(what))?
                .iter()
                .map(|item| item.as_i64().ok_or_else(|| malformed(what)))
                .collect()
        };
        let empty = Json::Array(Vec::new());
        let empty_object = Json::Object(IndexMap::new());
        result.entries = ints(data.get("entries").unwrap_or(&empty), "entries")?;
        result.entry_set = result.entries.iter().copied().collect();
        let problems = data.get("problems").unwrap_or(&empty_object);
        let rows = |name: &str| -> Result<Vec<&[Json]>, Error> {
            problems
                .get(name)
                .unwrap_or(&empty)
                .as_array()
                .ok_or_else(|| malformed(name))?
                .iter()
                .map(|row| row.as_array().ok_or_else(|| malformed(name)))
                .collect()
        };
        for row in rows("external_targets")? {
            let pair = ints(&Json::Array(row.to_vec()), "external_targets")?;
            let [addr, target] = pair[..] else {
                return Err(malformed("external_targets"));
            };
            result.external_targets.insert((addr, target), None);
        }
        result.illegal_reached = ints(
            problems.get("illegal_reached").unwrap_or(&empty),
            "illegal_reached",
        )?
        .into_iter()
        .collect();
        for row in rows("overlaps")? {
            let triple = ints(&Json::Array(row.to_vec()), "overlaps")?;
            let [addr, length, conflict] = triple[..] else {
                return Err(malformed("overlaps"));
            };
            result.overlaps.insert(addr, (length, conflict));
        }
        for row in rows("unresolved_indirect_sites")? {
            let [addr, op] = row else {
                return Err(malformed("unresolved_indirect_sites"));
            };
            let addr = addr
                .as_i64()
                .ok_or_else(|| malformed("unresolved_indirect_sites"))?;
            let op = op
                .as_str()
                .and_then(Op::from_name)
                .ok_or_else(|| malformed("unresolved_indirect_sites"))?;
            result
                .unresolved_indirect_sites
                .insert(addr, Insn::new(addr, 0, op));
        }
        let functions = data
            .get("functions")
            .unwrap_or(&empty)
            .as_array()
            .ok_or_else(|| malformed("functions"))?;
        for item in functions {
            let entry = item
                .get("entry")
                .ok_or_else(|| Error::new(ErrorKind::KeyError, "'entry'"))?
                .as_i64()
                .ok_or_else(|| malformed("entry"))?;
            let name = item
                .get("name")
                .ok_or_else(|| Error::new(ErrorKind::KeyError, "'name'"))?
                .clone();
            let mut function = Function::new(entry, name);
            function.tail_calls = ints(item.get("tail_calls").unwrap_or(&empty), "tail_calls")?;
            function.calls = ints(item.get("calls").unwrap_or(&empty), "calls")?;
            let insns = item
                .get("insns")
                .unwrap_or(&empty)
                .as_array()
                .ok_or_else(|| malformed("insns"))?;
            for pair in insns {
                let pair = ints(pair, "insns")?;
                let [addr, length] = pair[..] else {
                    return Err(malformed("insns"));
                };
                function.insn_lengths.insert(addr, length);
                if has_image {
                    let insn = result.insn_at(addr);
                    result.mark(&insn);
                    function.insns.insert(addr, insn);
                }
            }
            result.functions.insert(function.entry, function);
        }
        result.duplicated = count_duplicates(
            result
                .functions
                .values()
                .flat_map(|function| function.insn_lengths.keys()),
        );
        Ok(result)
    }

    /// The disassembly of the instruction at `addr`.
    pub fn describe(&self, addr: i64) -> String {
        format_insn(&self.insn_at(addr))
    }
}

fn read_lines(text: Option<&str>) -> Vec<&str> {
    text.map(splitlines).unwrap_or_default()
}

/// Parses `entries.txt` (`None` when missing): hex address, then free text.
///
/// # Errors
///
/// A `ValueError` `PATH:LINE: invalid entry line`.
pub fn read_entries(text: Option<&str>, path: &str) -> Result<IndexMap<i64, String>, Error> {
    let mut entries = IndexMap::new();
    for (index, line) in read_lines(text).into_iter().enumerate() {
        if strip(line).is_empty() {
            continue;
        }
        let fields = split_whitespace_once(line);
        let addr = parse_int(fields[0], 16)
            .map_err(|_| Error::value(format!("{path}:{}: invalid entry line", index + 1)))?;
        entries.insert(
            addr.mask(),
            fields.get(1).copied().unwrap_or_default().to_string(),
        );
    }
    Ok(entries)
}

/// Parses `indirect.txt` (`None` when missing): `kind source target` lines,
/// the kind lowercased.
///
/// # Errors
///
/// A `ValueError` `PATH:LINE: invalid edge line`.
pub fn read_edges(
    text: Option<&str>,
    path: &str,
) -> Result<IndexMap<i64, Vec<(String, i64)>>, Error> {
    let mut edges: IndexMap<i64, Vec<(String, i64)>> = IndexMap::new();
    for (index, line) in read_lines(text).into_iter().enumerate() {
        if strip(line).is_empty() {
            continue;
        }
        let invalid = || Error::value(format!("{path}:{}: invalid edge line", index + 1));
        let fields = split_whitespace(line);
        if fields.len() != 3 {
            return Err(invalid());
        }
        let kind = fields[0].to_lowercase();
        let source = parse_int(fields[1], 16).map_err(|_| invalid())?;
        let target = parse_int(fields[2], 16).map_err(|_| invalid())?;
        edges
            .setdefault(source.mask(), Vec::new)
            .push((kind, target.mask()));
    }
    Ok(edges)
}

/// Parses `names.json` (`None` when missing): its `functions` object of hex
/// address to name, keyed by exact decimal value.
///
/// # Errors
///
/// The `JSONDecodeError` of a malformed text, Python's `AttributeError` when
/// the document or its `functions` is not an object, and `int()`'s
/// `ValueError` for a key that is not hex.
pub fn read_names(text: Option<&str>) -> Result<IndexMap<String, Json>, Error> {
    let Some(text) = text else {
        return Ok(IndexMap::new());
    };
    let data = json::loads(text)?;
    let attribute = |value: &Json, name: &str| {
        Error::new(
            ErrorKind::AttributeError,
            format!("'{}' object has no attribute '{name}'", value.type_name()),
        )
    };
    let Json::Object(map) = &data else {
        return Err(attribute(&data, "get"));
    };
    let empty = Json::Object(IndexMap::new());
    let functions = map.get(&"functions".to_string()).unwrap_or(&empty);
    let Json::Object(functions) = functions else {
        return Err(attribute(functions, "items"));
    };
    let mut names = IndexMap::new();
    for (addr, name) in functions.iter() {
        let addr = parse_int(addr, 16).map_err(|error| Error::value(error.message))?;
        names.insert(addr.decimal(), name.clone());
    }
    Ok(names)
}

/// Analyses `image` with the database `db`: discovery, then functions and
/// table recovery to a fixed point, then speculative entries.
///
/// # Errors
///
/// Any database error, and the errors of [`Analysis::recover_tables`].
pub fn analyze(image: Image, db: Option<&Db>) -> Result<Analysis, Error> {
    let mut result = Analysis::new(image);
    result.read_db(db)?;
    result.discover();
    loop {
        result.build_functions();
        if result.recover_tables()? == 0 {
            break;
        }
        result.discover();
    }
    result.add_speculative_entries();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::indirect_db::SlotKind;
    use crate::test_support::*;

    fn with_db(chunks: &[(usize, Vec<u8>)], db: &Db) -> Analysis {
        analyze(build(chunks), Some(db)).expect("a valid database")
    }

    fn function(analysis: &Analysis, entry: i64) -> &Function {
        analysis.functions.get(&entry).expect("the function exists")
    }

    fn insn_addresses(function: &Function) -> Vec<i64> {
        function.insns.keys().copied().collect()
    }

    fn ops(function: &Function) -> Vec<&'static str> {
        function.insns.values().map(|insn| insn.op.name()).collect()
    }

    #[test]
    fn scanner_kind_renames_database_kinds() {
        // Arrange
        let kinds = [
            RecordKind::Slots(SlotKind::Bra),
            RecordKind::Slots(SlotKind::Uwoff),
            RecordKind::Walk,
        ];

        // Act
        let mapped = kinds.map(scanner_kind);

        // Assert
        assert_eq!(
            mapped,
            [TableKind::Branch, TableKind::Offset, TableKind::Walk]
        );
    }

    #[test]
    fn function_finalize_sorts_and_dedupes() {
        // Arrange
        let mut function = Function::new(0x200, Json::str("f"));
        function.add(Insn::new(0x204, 2, Op::Rts));
        function.add(Insn::new(0x200, 4, Op::Nop));
        function.calls = vec![0x500, 0x400, 0x500];
        function.tail_calls = vec![0x300, 0x300];

        // Act
        function.finalize();

        // Assert
        assert_eq!(insn_addresses(&function), [0x200, 0x204]);
        assert_eq!(function.calls, [0x400, 0x500]);
        assert_eq!(function.tail_calls, [0x300]);
        assert_eq!(
            function.to_json().dumps(),
            "{\"entry\":512,\"name\":\"f\",\"insns\":[[512,4],[516,2]],\"tail_calls\":[768],\"calls\":[1024,1280]}"
        );
    }

    #[test]
    fn function_name_text_dumps_non_strings() {
        // Arrange
        let named = Function::new(1, Json::str("boot"));
        let numbered = Function::new(1, Json::int(7));

        // Act
        let texts = (named.name_text(), numbered.name_text());

        // Assert
        assert_eq!(texts, ("boot".to_string(), "7".to_string()));
    }

    #[test]
    fn join_path_follows_os_path_join() {
        // Arrange
        let db = Db {
            dir: "db".to_string(),
            ..Db::default()
        };

        // Act
        let joined = [
            join_path("db", "a"),
            join_path("db/", "a"),
            join_path("", "a"),
            join_path("db", "/a"),
        ];

        // Assert
        assert_eq!(joined, ["db/a", "db/a", "a", "/a"]);
        assert_eq!(db.path(DB_FILES[0]), "db/entries.txt");
    }

    #[test]
    fn read_entries_and_edges_parse_and_report() {
        // Arrange
        let entries = "000300 caller\n\n0x400\n";
        let edges = "J 200 1000400\nc 204 500\n";

        // Act
        let read = read_entries(Some(entries), "db/entries.txt").expect("valid entries");
        let edge_map = read_edges(Some(edges), "db/indirect.txt").expect("valid edges");
        let bad_entry = read_entries(Some("zz\n"), "e").expect_err("bad hex");
        let bad_edge = read_edges(Some("\nj 200\n"), "i").expect_err("two fields");

        // Assert
        let pairs: Vec<(i64, String)> = read
            .iter()
            .map(|(&addr, note)| (addr, note.clone()))
            .collect();
        assert_eq!(
            pairs,
            [(0x300, "caller".to_string()), (0x400, String::new())]
        );
        assert_eq!(edge_map.get(&0x200), Some(&vec![("j".to_string(), 0x400)]));
        assert_eq!(bad_entry.message, "e:1: invalid entry line");
        assert_eq!(bad_edge.message, "i:2: invalid edge line");
    }

    #[test]
    fn read_names_keys_exact_decimal_values() {
        // Arrange
        let text = r#"{"functions": {"200": "boot", "0x200": "again", "10000000000000000": 3}}"#;

        // Act
        let names = read_names(Some(text)).expect("valid names");
        let not_object = read_names(Some("[]")).expect_err("a list");
        let missing = read_names(None).expect("a missing file");

        // Assert
        let keys: Vec<&String> = names.keys().collect();
        assert_eq!(keys, ["512", "18446744073709551616"]);
        assert_eq!(names.get(&"512".to_string()), Some(&Json::str("again")));
        assert_eq!(not_object.message, "'list' object has no attribute 'get'");
        assert!(missing.is_empty());
    }

    #[test]
    fn reset_and_exception_vectors_are_entries() {
        // Arrange
        let image = build_with_vectors(
            &[(0x200, RTS.to_vec()), (0x300, RTE.to_vec())],
            &[(0x60, 0x300)],
        );

        // Act
        let analysis = analyze_plain(image);

        // Assert
        assert_eq!(ops(function(&analysis, 0x200)), ["rts"]);
        assert_eq!(ops(function(&analysis, 0x300)), ["rte"]);
        assert!(analysis.is_entry(0x300));
    }

    #[test]
    fn call_discovery_reaches_a_fixed_point() {
        // Arrange
        let chunks = [
            (0x200, concat(&[&jsr(0x400), &RTS])),
            (0x400, concat(&[&jsr(0x500), &RTS])),
            (0x500, RTS.to_vec()),
        ];

        // Act
        let analysis = analyze_plain(build(&chunks));

        // Assert
        assert_eq!(function(&analysis, 0x200).calls, [0x400]);
        assert_eq!(function(&analysis, 0x400).calls, [0x500]);
        assert!(function(&analysis, 0x200).tail_calls.is_empty());
    }

    #[test]
    fn fallthrough_into_an_entry_is_a_tail_call() {
        // Arrange
        let chunks = [
            (0x200, concat(&[&NOP, &NOP])),
            (0x204, RTS.to_vec()),
            (0x300, concat(&[&jsr(0x204), &RTS])),
        ];

        // Act
        let analysis = with_db(&chunks, &db("000300 caller\n", "", ""));

        // Assert
        assert_eq!(insn_addresses(function(&analysis, 0x200)), [0x200, 0x202]);
        assert_eq!(function(&analysis, 0x200).tail_calls, [0x204]);
    }

    #[test]
    fn a_shared_tail_is_duplicated() {
        // Arrange
        let chunks = [
            (0x200, bra_w(0x200, 0x400)),
            (0x300, bra_w(0x300, 0x400)),
            (0x400, concat(&[&MOVEQ_D0, &RTS])),
        ];

        // Act
        let analysis = with_db(&chunks, &db("000300 second entry\n", "", ""));

        // Assert
        assert_eq!(analysis.duplicated_instruction_count(), 2);
        let duplicated: Vec<i64> = analysis.duplicated.keys().copied().collect();
        assert_eq!(duplicated, [0x400, 0x402]);
    }

    #[test]
    fn a_word_jump_reaches_a_ram_segment() {
        // Arrange
        let mut image = build(&[(0x200, vec![0x4E, 0xF8, 0x90, 0x00])]);
        image
            .add_segment(0x1FF_9000, &RTS, "ram_code")
            .expect("a free range");

        // Act
        let analysis = analyze_plain(image);

        // Assert
        assert_eq!(function(&analysis, 0x200).tail_calls, [0xFF_9000]);
        assert_eq!(ops(function(&analysis, 0xFF_9000)), ["rts"]);
        assert!(analysis.external_targets.is_empty());
        assert!(analysis.crosses_segment(0x200, 0xFF_9000));
        assert!(!analysis.crosses_segment(0x200, 0x300));
    }

    #[test]
    fn a_segment_crossing_branch_is_an_entry() {
        // Arrange
        let mut image = build(&[
            (0x200, concat(&[&[0x64, 0x00, 0x0D, 0xFE], &RTS])),
            (0xFFE, NOP.to_vec()),
        ]);
        image
            .add_segment(0x1000, &RTS, "tail")
            .expect("a free range");

        // Act
        let analysis = analyze(image, Some(&db("000FFE falls in\n", "", ""))).expect("valid");

        // Assert
        assert_eq!(function(&analysis, 0x200).tail_calls, [0x1000]);
        assert_eq!(function(&analysis, 0xFFE).tail_calls, [0x1000]);
    }

    #[test]
    fn indirect_sites_resolve_through_edges() {
        // Arrange
        let unresolved = [(0x200, JMP_A0.to_vec())];
        let jump = [(0x200, JMP_A0.to_vec()), (0x400, RTS.to_vec())];
        let call = [(0x200, concat(&[&JSR_A0, &RTS])), (0x400, RTS.to_vec())];

        // Act
        let plain = analyze_plain(build(&unresolved));
        let jumped = with_db(&jump, &db("", "j 200 400\n", ""));
        let called = with_db(&call, &db("", "c 200 400\n", ""));

        // Assert
        let sites: Vec<i64> = plain.unresolved_indirect_sites.keys().copied().collect();
        assert_eq!(sites, [0x200]);
        assert_eq!(function(&jumped, 0x200).tail_calls, [0x400]);
        assert!(jumped.unresolved_indirect_sites.is_empty());
        assert_eq!(function(&called, 0x200).calls, [0x400]);
        assert_eq!(called.indirect_targets(0x200, "c"), [0x400]);
        assert!(called.indirect_targets(0x200, "j").is_empty());
    }

    #[test]
    fn problems_are_recorded() {
        // Arrange
        let illegal = [(0x200, vec![0x4A, 0xFC])];
        let external = [
            (0x200, concat(&[&jsr(0x300), &jmp(0xFF_EA70)])),
            (0x300, concat(&[&jsr(0xFF_EA70), &RTS])),
        ];
        let misaligned = [
            (0x200, vec![0x20, 0x3C, 0x12, 0x34, 0x56, 0x78]),
            (0x300, bra_w(0x300, 0x202)),
        ];

        // Act
        let illegal = analyze_plain(build(&illegal));
        let external = analyze_plain(build(&external));
        let misaligned = with_db(&misaligned, &db("000300 misaligned\n", "", ""));

        // Assert
        assert_eq!(
            illegal.illegal_reached.iter().copied().collect::<Vec<_>>(),
            [0x200]
        );
        assert!(external.external_targets.contains_key(&(0x206, 0xFF_EA70)));
        assert!(external.external_targets.contains_key(&(0x300, 0xFF_EA70)));
        assert!(function(&external, 0x300).calls.is_empty());
        let overlap = misaligned
            .overlaps
            .get(&0x202)
            .or(misaligned.overlaps.get(&0x200));
        assert!(overlap.is_some());
    }

    #[test]
    fn mark_fills_the_code_map() {
        // Arrange
        let image = build(&[(0x200, concat(&[&jsr(0x400), &RTS])), (0x400, RTS.to_vec())]);

        // Act
        let analysis = analyze_plain(image);

        // Assert
        assert_eq!(&analysis.code_map[0x200..0x207], [1, 2, 2, 2, 2, 2, 1]);
        assert!(analysis.instruction_starts.contains(&0x206));
        assert_eq!(
            analysis.describe(0x206),
            format_insn(&analysis.insn_at(0x206))
        );
    }

    #[test]
    fn names_come_from_the_database_or_the_address() {
        // Arrange
        let chunks = [(0x200, concat(&[&jsr(0x400), &RTS])), (0x400, RTS.to_vec())];

        // Act
        let analysis = with_db(&chunks, &db("", "", "\"000200\": \"boot\""));

        // Assert
        assert_eq!(function(&analysis, 0x200).name, Json::str("boot"));
        assert_eq!(analysis.name_for(0x400), Json::str("fn_000400"));
    }

    #[test]
    fn save_and_load_round_trip() {
        // Arrange
        let chunks = [(0x200, concat(&[&jsr(0x400), &RTS])), (0x400, RTS.to_vec())];
        let analysis = analyze_plain(build(&chunks));
        let text = analysis.save_text();

        // Act
        let loaded = Analysis::load(&text, Some(build(&chunks))).expect("a saved analysis");
        let bare = Analysis::load(&text, None).expect("a saved analysis");

        // Assert
        assert_eq!(loaded.save_text(), text);
        assert_eq!(loaded.functions, analysis.functions);
        assert!(function(&bare, 0x200).insns.is_empty());
        assert_eq!(
            function(&bare, 0x200).insn_lengths,
            function(&analysis, 0x200).insn_lengths
        );
    }

    #[test]
    fn load_reports_malformed_documents() {
        // Arrange
        let no_entry = r#"{"functions": [{"name": "x"}]}"#;
        let bad_entries = r#"{"entries": "x"}"#;

        // Act
        let missing = Analysis::load(no_entry, None).expect_err("no entry");
        let malformed = Analysis::load(bad_entries, None).expect_err("entries not a list");
        let not_json = Analysis::load("{", None).expect_err("not JSON");

        // Assert
        assert_eq!(
            (missing.kind, missing.message.as_str()),
            (ErrorKind::KeyError, "'entry'")
        );
        assert_eq!(malformed.kind, ErrorKind::TypeError);
        assert_eq!(not_json.kind, ErrorKind::JSONDecodeError);
    }

    #[test]
    fn database_tables_and_speculative_entries() {
        // Arrange
        let chunks = [
            (0x200, concat(&[&JMP_A0])),
            (0x300, bra_w(0x300, 0x400)),
            (0x304, bra_w(0x304, 0x410)),
            (0x400, RTS.to_vec()),
            (0x410, RTS.to_vec()),
            (0x500, concat(&[&jsr(0x600), &RTS])),
            (0x600, RTS.to_vec()),
        ];
        let mut database = db("", "", "");
        database.indirect_sites =
            Some("table 200 bra 300 4 2 limit@1F0\nspec - 500 rule from@1\n".to_string());

        // Act
        let analysis = with_db(&chunks, &database);

        // Assert
        let table = analysis.jump_tables.get(&0x200).expect("a database table");
        assert_eq!((table.kind, table.idiom), (TableKind::Branch, Idiom::Db));
        assert_eq!(table.targets, [0x300, 0x304]);
        assert_eq!(table.bound, "limit@0001F0");
        let speculative: Vec<i64> = analysis.speculative_entries.iter().copied().collect();
        assert_eq!(speculative, [0x500, 0x600]);
        assert!(analysis.entries.contains(&0x600));
        assert_eq!(analysis.functions.keys().last(), Some(&0x600));
    }

    #[test]
    fn debug_summarises_instead_of_dumping_the_code_map() {
        // Arrange
        let analysis = analyze_plain(build(&[(0x200, RTS.to_vec())]));

        // Act
        let text = format!("{analysis:?}");

        // Assert
        assert!(text.contains("functions: 2"));
        assert!(text.len() < 1000);
    }

    #[test]
    fn stages_can_run_one_by_one() {
        // Arrange
        let mut analysis = Analysis::new(build(&[
            (0x200, concat(&[&jsr(0x400), &RTS])),
            (0x400, RTS.to_vec()),
        ]));
        analysis.read_db(None).expect("no database");

        // Act
        analysis.discover();
        analysis.build_functions();
        let added = analysis.recover_tables().expect("no tables");
        analysis.add_speculative_entries();

        // Assert
        assert_eq!(added, 0);
        assert_eq!(analysis.entries, [0x100, 0x200, 0x400]);
        let mut walked = Function::new(0x400, analysis.name_for(0x400));
        analysis.walk_body(&mut walked);
        assert_eq!(insn_addresses(&walked), [0x400]);
        let marked = analysis.insn_at(0x400);
        analysis.mark(&marked);
        assert_eq!(analysis.code_map[0x400], 1);
    }
}
