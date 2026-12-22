//! Writes what the harness needs to check one function: its facts and starting states, and the original.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use regex::Regex;
use ristar_translator::{Database, ExitKind, Mode, content_lines, parse_hex};

use super::calls::{Code, Function};
use super::checkable::{function_names, sync_lists};
use super::counts::Count;
use super::facts::{Counter, Facts};
use super::flow::{Effects, Locations};
use super::leaf::Leaf;
use super::states::{self, Constraint, Place, State};

/// How often a state written by hand is tried, each time with other values around it.
const VARIANTS: usize = 64;

// `cycle_end` is INT64_MAX in every state, so the real INSN never stops here; leaving that out keeps its
// `return` out of the translated body.
const ORIGINAL_START: &str = r#"#include "m68k.h"
#include "bus.h"

#undef INSN
void verify_leaf_original_insn(struct cpu *c, uint32_t pc);
void verify_leaf_original_exit(struct cpu *c, uint32_t target);

#define INSN(pc_, cost_) do { \
  c->cycles += c->pending; \
  c->pending = 0; \
  verify_leaf_original_insn(c, (uint32_t)(pc_)); \
  c->insn_pc = (uint32_t)(pc_); \
  c->pending = (cost_); \
} while (0);
"#;

/// The original's C, with every function it leaves for reporting that instead.
pub fn original_source(translated: &str) -> Result<String> {
    let mut source = ORIGINAL_START.to_string();
    let leaves_for: BTreeSet<&str> = Regex::new(r"\bfn_[0-9A-F]{6}\b")?
        .find_iter(translated)
        .map(|found| found.as_str())
        .collect();
    for function in leaves_for {
        let target = &function["fn_".len()..];
        write!(
            source,
            "\nvoid {function}(struct cpu *c)\n{{\n  verify_leaf_original_exit(c, 0x{target}u);\n}}\n"
        )?;
    }
    Ok(source + "\n" + translated)
}

struct Header(String);

impl Header {
    fn define(&mut self, name: &str, value: impl std::fmt::Display) {
        self.0.push_str(&format!("#define {name} {value}\n"));
    }

    /// An array and its length; C has no empty arrays, so an empty one gets a zero.
    fn array(&mut self, kind: &str, name: &str, count: Option<&str>, rows: Vec<String>) {
        if let Some(count) = count {
            self.define(count, rows.len());
        }
        let rows = if rows.is_empty() {
            let is_struct = kind.starts_with("struct");
            vec![if is_struct { "{ 0 }" } else { "0" }.to_string()]
        } else {
            rows
        };
        self.0.push_str(&format!(
            "static const {kind} {name}[] = {{\n  {}\n}};\n",
            rows.join(",\n  ")
        ));
    }

    fn addresses<'a>(
        &mut self,
        name: &str,
        count: &str,
        addresses: impl IntoIterator<Item = &'a i64>,
    ) {
        let addresses = addresses.into_iter();
        let rows = addresses.map(|address| format!("0x{address:06X}u"));
        self.array("uint32_t", name, Some(count), rows.collect());
    }

    fn pairs<'a>(
        &mut self,
        kind: &str,
        name: &str,
        count: &str,
        pairs: impl IntoIterator<Item = &'a (i64, i64)>,
    ) {
        let pairs = pairs.into_iter();
        let rows = pairs.map(|(from, to)| format!("{{ 0x{from:06X}u, 0x{to:06X}u }}"));
        self.array(kind, name, Some(count), rows.collect());
    }

    fn flags(&mut self, name: &str, flags: impl Iterator<Item = bool>) {
        let rows = flags.map(|flag| u8::from(flag).to_string());
        self.array("uint8_t", name, None, rows.collect());
    }

    fn flow(&mut self, leaf: &Leaf) {
        let mut steps = Vec::new();
        let mut insns = Vec::new();
        for insn in leaf.insns.values() {
            let effects = Effects::of(insn);
            let Locations {
                registers, flags, ..
            } = effects.decides;
            insns.push(format!(
                "{{ 0x{registers:X}ull, 0x{:X}ull, {}, {}, {flags}, {}, {} }}",
                effects.address_registers,
                steps.len(),
                effects.steps.len(),
                effects.reads,
                effects.writes
            ));
            steps.extend(effects.steps.iter().map(|step| {
                let (sets, uses) = (step.sets, step.uses);
                format!(
                    "{{ 0x{:X}ull, 0x{:X}ull, {}, {}, {}, {} }}",
                    sets.registers,
                    uses.registers,
                    sets.flags,
                    uses.flags,
                    uses.memory,
                    sets.memory
                )
            }));
        }
        self.array("struct flow_group", "case_flow_groups", None, steps);
        self.array("struct flow_insn", "case_flow", None, insns);
    }

    fn facts(&mut self, leaf: &Leaf, facts: &Facts) {
        for (name, count) in ["zero", "one", "many"].into_iter().zip(Count::ALL) {
            let loops = facts.impossible_counts.iter();
            self.flags(
                &format!("case_loop_proven_{name}"),
                loops.map(|counts| counts.contains(&count)),
            );
        }
        let divides = facts.divides.iter().map(|divide| {
            let register = divide.register.map_or(-1, i32::from);
            let never = u8::from(divide.never_by_zero);
            format!("{{ 0x{:06X}u, {register}, {never} }}", divide.site)
        });
        self.array(
            "struct verify_divide",
            "case_divides",
            Some("CASE_DIVIDE_COUNT"),
            divides.collect(),
        );
        let counters = facts.counters.iter().map(|counter| {
            let values = &counter.passed.values;
            let most = values.iter().max().copied().unwrap_or(0);
            let loops = counter
                .loops
                .iter()
                .fold(0_u64, |bits, index| bits | 1 << index);
            format!(
                "{{ {}, {}, 0x{most:X} > COUNTER_CAP, 0x{loops:X}ull }}",
                counter.register,
                values.len()
            )
        });
        self.array(
            "struct verify_counter",
            "case_counters",
            Some("CASE_COUNTER_COUNT"),
            counters.collect(),
        );
        let edges = leaf.edges.iter();
        self.flags(
            "case_edge_dead",
            edges.map(|edge| facts.dead_edges.contains(edge)),
        );
        let insns = leaf.insns.keys();
        self.flags(
            "case_insn_dead",
            insns.map(|address| facts.dead_insns.contains(address)),
        );
    }

    /// Returns where each jump through a table goes.
    fn exits(
        &mut self,
        leaf: &Leaf,
        function: &Function,
        tables: &BTreeMap<i64, [Vec<i64>; 2]>,
    ) -> Vec<Vec<i64>> {
        let mut exits = Vec::new();
        let mut entries = Vec::new();
        let mut passed = BTreeSet::new();
        let mut targets_of_sites = Vec::new();
        for exit in function.exits.values().flatten() {
            let next = exit.site + i64::from(leaf.insns[&exit.site].length);
            let kind = match (exit.kind, exit.target) {
                (ExitKind::Return(_) | ExitKind::Trap | ExitKind::Stop, _) => "EXIT_RETURN",
                (_, None) => "EXIT_COMPUTED",
                (_, Some(target)) if target == next => "EXIT_FALL",
                (_, Some(_)) => "EXIT_JUMP",
            };
            let target = exit.target.unwrap_or(0);
            exits.push(format!(
                "{{ 0x{:06X}u, 0x{target:06X}u, {kind} }}",
                exit.site
            ));
            if kind != "EXIT_COMPUTED" {
                continue;
            }
            let Some([bases, targets]) = tables.get(&exit.site) else {
                continue;
            };
            let source = leaf.insns[&exit.site].src;
            if source.is_some_and(|operand| operand.mode == Mode::Index) {
                passed.extend(bases);
            }
            entries.extend(targets.iter().map(|&target| (exit.site, target)));
            targets_of_sites.push(targets.clone());
        }
        self.array(
            "struct verify_exit",
            "case_exits",
            Some("CASE_EXIT_COUNT"),
            exits,
        );
        self.pairs(
            "struct verify_jump_target",
            "case_jump_targets",
            "CASE_JUMP_TARGET_COUNT",
            &entries,
        );
        self.addresses("case_passed_tables", "CASE_PASSED_TABLE_COUNT", passed);
        targets_of_sites
    }

    fn states(&mut self, states: &[&State]) {
        let mut constraints = Vec::new();
        let mut lines = Vec::new();
        for state in states {
            lines.push(format!("{{ {}, {} }}", constraints.len(), state.len()));
            constraints.extend(state.iter().map(|constraint| {
                let Constraint { place, at, value } = *constraint;
                format!("{{ {}, {at}, 0x{value:08X}u }}", place as u8)
            }));
        }
        self.array(
            "struct directed_constraint",
            "directed_constraints",
            None,
            constraints,
        );
        self.array(
            "struct directed_state",
            "directed_states",
            Some("DIRECTED_STATE_COUNT"),
            lines,
        );
    }
}

/// The fields of `struct cpu`, each of which a rewrite must leave as the original does.
fn cpu_fields() -> Result<Vec<String>> {
    let header = fs::read_to_string("src/platform/m68k.h")?;
    let body = header
        .split_once("struct cpu {")
        .context("no struct cpu")?
        .1;
    let body = body.split_once("};").context("no end of struct cpu")?.0;
    let field = Regex::new(r"(\w+)(\[\d+\])?\s*[,;]")?;
    let fields = field.captures_iter(body).map(|found| {
        let name = &found[1];
        let element = if found.get(2).is_some() { "[0]" } else { "" };
        format!(
            "{{ \"{name}\", offsetof(struct cpu, {name}), sizeof(((struct cpu *)0)->{name}), \
             sizeof(((struct cpu *)0)->{name}{element}) }}"
        )
    });
    Ok(fields.collect())
}

/// Where a jump table stands and what it leads to, for each jump that goes through one.
fn jump_tables(database: &Database) -> Result<BTreeMap<i64, [Vec<i64>; 2]>> {
    let mut tables = BTreeMap::new();
    for (_, line) in content_lines(&database.tables) {
        let mut fields = line.split_whitespace();
        let (Some(site), Some(bases)) = (fields.next(), fields.next()) else {
            continue;
        };
        let bases: Result<_, _> = bases.split(',').map(parse_hex).collect();
        let targets: Result<BTreeSet<_>, _> = fields.map(parse_hex).collect();
        tables.insert(parse_hex(site)?, [bases?, targets?.into_iter().collect()]);
    }
    Ok(tables)
}

fn check_sync(leaf: &Leaf, sync: &BTreeSet<i64>) -> Result<()> {
    for point in sync {
        ensure!(
            leaf.insns.contains_key(point),
            "sync point {point:06X} is not an instruction start"
        );
    }
    let insns = leaf.insns.keys().copied();
    let mut looping: BTreeSet<i64> = insns.filter(|address| !sync.contains(address)).collect();
    loop {
        let goes_on = |address: &i64| {
            leaf.successors(*address)
                .any(|next| looping.contains(&next))
        };
        let left: BTreeSet<i64> = looping.iter().copied().filter(goes_on).collect();
        if left.len() == looping.len() {
            break;
        }
        looping = left;
    }
    if let Some(address) = looping.first() {
        anyhow::bail!("the control-flow cycle after {address:06X} has no sync point");
    }
    Ok(())
}

fn counter_states(counters: &[Counter]) -> Vec<State> {
    let values = counters.iter().flat_map(|counter| {
        let values = counter.passed.values.iter();
        values.map(|&value| (u32::from(counter.register), value))
    });
    let state = |(at, value)| {
        vec![Constraint {
            place: Place::DataWord,
            at,
            value: u32::from(value),
        }]
    };
    values.map(state).collect()
}

/// The data for the harness: `literals` are the numbers the rewrite mentions.
pub fn header(
    code: &Code,
    database: &Database,
    rom: &[u8],
    entry: i64,
    seed: u64,
    literals: &BTreeSet<u32>,
) -> Result<String> {
    let leaf = Leaf::new(entry, &code.functions[&entry]);
    let facts = Facts::new(code, rom, entry)?;
    ensure!(
        function_names()?.contains_key(&entry),
        "add a name for {entry:06X} to db/names/functions.txt"
    );
    let listed = sync_lists(&database.replacements)?.remove(&entry);
    let listed = listed.context("add the function to src/game/replacements.txt")?;
    ensure!(
        !listed.contains(&entry),
        "the sync list names the entry {entry:06X}, which always is a sync point"
    );
    let sync: BTreeSet<i64> = listed.into_iter().chain([entry]).collect();
    check_sync(&leaf, &sync)?;
    let unknown = facts.unknown_counters();
    ensure!(
        unknown.is_empty(),
        "caller_counter_unknown\n{}",
        unknown.join("\n")
    );

    let mut header = Header(String::new());
    header.define("CASE_ENTRY", format!("0x{entry:06X}u"));
    header.define("CASE_ORIGINAL", format!("orig_{entry:06X}"));
    header.define("CASE_CANDIDATE", format!("hand_{entry:06X}"));
    header.array(
        "struct cpu_field",
        "cpu_fields",
        Some("CPU_FIELD_COUNT"),
        cpu_fields()?,
    );
    header.addresses("case_syncs", "CASE_SYNC_COUNT", &sync);
    header.addresses("case_insns", "CASE_INSN_COUNT", leaf.insns.keys());
    header.flow(&leaf);

    let targets_of_sites = header.exits(&leaf, &code.functions[&entry], &jump_tables(database)?);
    header.pairs(
        "struct verify_edge",
        "case_edges",
        "CASE_EDGE_COUNT",
        &leaf.edges,
    );
    header.pairs(
        "struct verify_loop",
        "case_loops",
        "CASE_LOOP_COUNT",
        &leaf.loops,
    );
    header.facts(&leaf, &facts);

    let literals: Vec<u32> = literals.iter().copied().collect();
    let numbers = states::numbers(&leaf, &targets_of_sites, &literals, seed.wrapping_add(2));
    header.array(
        "uint32_t",
        "case_pool",
        Some("CASE_POOL_COUNT"),
        numbers
            .iter()
            .map(|number| format!("0x{number:08X}u"))
            .collect(),
    );
    let by_hand = format!("src/game/hand/fn_{entry:06X}.states.txt");
    let by_hand = if Path::new(&by_hand).exists() {
        states::written_by_hand(&fs::read_to_string(&by_hand)?).context(by_hand)?
    } else {
        Vec::new()
    };
    let counted = counter_states(&facts.counters);
    let paired = states::paired(&leaf, &literals, &numbers, seed);
    let repeated = if paired.is_empty() { 1 } else { VARIANTS };
    header.define("DIRECTED_VARIANTS", VARIANTS / repeated);
    header.define("DIRECTED_WRITER_LINE_COUNT", by_hand.len());
    header.define("DIRECTED_WRITER_STATE_COUNT", by_hand.len() * repeated);
    header.define("COUNTER_LINE_COUNT", counted.len());
    let by_hand = std::iter::repeat_n(&by_hand, repeated).flatten();
    let states: Vec<&State> = by_hand.chain(&counted).chain(&paired).collect();
    header.states(&states);
    Ok(header.0)
}
