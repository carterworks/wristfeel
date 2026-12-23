//! Writes what the harness needs to check one function: its facts and starting states, and the original.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use regex::Regex;
use ristar_dev::compare::case::{
    ByHand, Case, Constraint, Counter, Divide, Edge, Exit, ExitKind, Insn, Loop, Place, State,
};
use ristar_dev::compare::cpu;
use ristar_translator::{
    Database, ExitKind as TranslatedExit, Mode, PROCESSOR, content_lines, parse_hex, prototype,
    sync_lists, wrapper_code,
};

use super::calls::{Code, Function};
use super::checkable::function_names;
use super::facts::{self, Facts};
use super::flow::effects;
use super::leaf::Leaf;
use super::states;

/// How often a state written by hand is tried, each time with other values around it.
const VARIANTS: usize = 64;

// `cycle_end` is INT64_MAX in every state, so the real INSN never stops here; leaving that out keeps its
// `return` out of the translated body.
const HARNESS: &str = r#"
uint8_t rd8(uint32_t addr);
uint16_t rd16(uint32_t addr);
uint32_t rd32(uint32_t addr);
void wr8(uint32_t addr, uint8_t value);
void wr16(uint32_t addr, uint16_t value);
void wr32(uint32_t addr, uint32_t value);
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

/// The program that compares: the original's C, with every function it leaves for reporting that instead.
pub fn original_source(translated: &str, entry: i64) -> Result<String> {
    let mut source = [PROCESSOR, HARNESS, &cpu::layout_check()].concat();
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
    let (declared, wrapper) = (prototype(entry), wrapper_code("rewrite", entry));
    let end = format!(
        "\n{declared}\n{wrapper}\
         int ristar_compare(void (*original)(struct cpu *), void (*rewrite)(struct cpu *));\n\
         int main(void) {{ return ristar_compare(orig_{entry:06X}, rewrite); }}\n"
    );
    Ok(source + "\n" + translated + &end)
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

fn counter_states(counters: &[facts::Counter]) -> Vec<State> {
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

fn insns(leaf: &Leaf, facts: &Facts, sync: &BTreeSet<i64>) -> Vec<Insn> {
    let insns = leaf.insns.iter().map(|(address, insn)| Insn {
        address: *address as u32,
        effects: effects(insn),
        is_sync: sync.contains(address),
        is_dead: facts.dead_insns.contains(address),
    });
    insns.collect()
}

fn edges(leaf: &Leaf, facts: &Facts) -> Vec<Edge> {
    let edges = leaf.edges.iter().map(|edge| Edge {
        from: edge.0 as u32,
        to: edge.1 as u32,
        is_dead: facts.dead_edges.contains(edge),
    });
    edges.collect()
}

fn loops(leaf: &Leaf, facts: &Facts) -> Vec<Loop> {
    let loops = leaf.loops.iter().zip(&facts.impossible_counts);
    let loops = loops.map(|((head, back), impossible)| Loop {
        head: *head as u32,
        back: *back as u32,
        impossible: impossible.clone(),
    });
    loops.collect()
}

fn divides(facts: &Facts) -> Vec<Divide> {
    let divides = facts.divides.iter().map(|divide| Divide {
        site: divide.site as u32,
        register: divide.register,
        never_by_zero: divide.never_by_zero,
    });
    divides.collect()
}

fn counters(facts: &Facts) -> Vec<Counter> {
    let counters = facts.counters.iter().map(|counter| {
        let values = &counter.passed.values;
        Counter {
            register: counter.register,
            loops: counter.loops.clone(),
            values: values.len(),
            highest: values.iter().max().copied().unwrap_or(0),
        }
    });
    counters.collect()
}

/// How a function is left.
#[derive(Default)]
struct Exits {
    exits: Vec<Exit>,
    jump_targets: Vec<(u32, u32)>,
    passed_tables: BTreeSet<u32>,
    /// Where each jump through a table goes.
    tables: Vec<Vec<i64>>,
}

impl Exits {
    fn new(leaf: &Leaf, function: &Function, tables: &BTreeMap<i64, [Vec<i64>; 2]>) -> Exits {
        let mut exits = Exits::default();
        for exit in function.exits.values().flatten() {
            let insn = &leaf.insns[&exit.site];
            let kind = match (exit.kind, exit.target) {
                (TranslatedExit::Return(_) | TranslatedExit::Trap | TranslatedExit::Stop, _) => {
                    ExitKind::Return
                }
                (_, None) => ExitKind::Computed,
                (_, Some(target)) if target == exit.site + i64::from(insn.length) => ExitKind::Fall,
                (_, Some(_)) => ExitKind::Jump,
            };
            let site = exit.site as u32;
            let target = exit.target.unwrap_or(0) as u32;
            exits.exits.push(Exit { site, target, kind });
            let table = tables.get(&exit.site);
            let Some([bases, targets]) = table.filter(|_| kind == ExitKind::Computed) else {
                continue;
            };
            if insn.src.is_some_and(|operand| operand.mode == Mode::Index) {
                exits
                    .passed_tables
                    .extend(bases.iter().map(|base| *base as u32));
            }
            let targets_here = targets.iter().map(|target| (site, *target as u32));
            exits.jump_targets.extend(targets_here);
            exits.tables.push(targets.clone());
        }
        exits
    }
}

/// The data for the harness: `literals` are the numbers the rewrite mentions.
pub fn case(
    code: &Code,
    database: &Database,
    rom: &[u8],
    entry: i64,
    seed: u64,
    literals: &BTreeSet<u32>,
) -> Result<Case> {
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

    let exits = Exits::new(&leaf, &code.functions[&entry], &jump_tables(database)?);
    let literals: Vec<u32> = literals.iter().copied().collect();
    let pool = states::numbers(&leaf, &exits.tables, &literals, seed.wrapping_add(2));
    let by_hand = format!("src/game/hand/fn_{entry:06X}.states.txt");
    let by_hand = if Path::new(&by_hand).exists() {
        states::written_by_hand(&fs::read_to_string(&by_hand)?).context(by_hand)?
    } else {
        Vec::new()
    };
    let paired = states::paired(&leaf, &literals, &pool, seed);
    let repeats = if paired.is_empty() { 1 } else { VARIANTS };
    Ok(Case {
        insns: insns(&leaf, &facts, &sync),
        edges: edges(&leaf, &facts),
        loops: loops(&leaf, &facts),
        exits: exits.exits,
        jump_targets: exits.jump_targets,
        passed_tables: exits.passed_tables.into_iter().collect(),
        divides: divides(&facts),
        counters: counters(&facts),
        pool,
        by_hand: ByHand {
            states: by_hand,
            repeats,
        },
        counted: counter_states(&facts.counters),
        paired,
        variants: VARIANTS / repeats,
    })
}
