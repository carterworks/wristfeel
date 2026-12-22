//! Where a hand-written function must let an interrupt in: often enough that no stretch between two such
//! points, a lump, takes too long.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use ristar_translator::{Insn, Mode, Op, Program};

use super::calls::Code;
use super::checkable::function_names;
use super::leaf::Leaf;
use super::listing;

const MOST_CLOCKS: i64 = 1120;

struct Clocks {
    base: i64,
    least_extra: i64,
    most_extra: i64,
}

struct Lump {
    least: i64,
    most: i64,
    /// The instructions of its slowest path.
    slowest: Vec<i64>,
}

struct Points<'a> {
    leaf: Leaf<'a>,
    clocks: BTreeMap<i64, Clocks>,
}

/// What an instruction may take beyond its base cost.
fn extra(insn: &Insn, bound: i64) -> (i64, i64) {
    let by_immediate = insn.src.is_some_and(|operand| operand.mode == Mode::Imm);
    let is_shift = matches!(
        insn.op,
        Op::Asl | Op::Asr | Op::Lsl | Op::Lsr | Op::Rol | Op::Ror | Op::Roxl | Op::Roxr
    );
    if insn.op == Op::Bcc && insn.length == 2 {
        (-14, 0)
    } else if insn.op == Op::Dbcc {
        (-14, bound)
    } else if insn.op == Op::Movem || (is_shift && by_immediate) {
        (bound, bound)
    } else {
        (0, bound)
    }
}

impl Points<'_> {
    fn after(&self, address: i64, sync: &BTreeSet<i64>) -> Vec<i64> {
        let next = self.leaf.successors(address);
        next.filter(|next| !sync.contains(next)).collect()
    }

    fn lump(&self, sync: &BTreeSet<i64>, start: i64) -> Result<Lump> {
        let mut bounds: BTreeMap<i64, Option<(i64, i64)>> = BTreeMap::new();
        let mut work = vec![start];
        while let Some(&address) = work.last() {
            if bounds.get(&address).is_some_and(Option::is_some) {
                work.pop();
                continue;
            }
            let after = self.after(address, sync);
            if bounds.insert(address, None).is_none() {
                for next in &after {
                    match bounds.get(next) {
                        None => work.push(*next),
                        Some(Some(_)) => {}
                        Some(None) => {
                            bail!("the control-flow cycle through {next:06X} has no sync point")
                        }
                    }
                }
                if work.last() != Some(&address) {
                    continue;
                }
            }
            let known = after.iter().filter_map(|next| bounds[next]);
            let clocks = &self.clocks[&address];
            let least = known.clone().map(|(least, _)| least).min().unwrap_or(0);
            let most = known.map(|(_, most)| most).max().unwrap_or(0);
            let total = (
                clocks.base + clocks.least_extra + least,
                clocks.base + clocks.most_extra + most,
            );
            bounds.insert(address, Some(total));
            work.pop();
        }
        let mut slowest = vec![start];
        let mut here = start;
        while let Some(next) = self
            .after(here, sync)
            .into_iter()
            .rev()
            .max_by_key(|next| bounds[next].map(|(_, most)| most))
        {
            slowest.push(next);
            here = next;
        }
        let (least, most) = bounds[&start].context("a lump without bounds")?;
        Ok(Lump {
            least,
            most,
            slowest,
        })
    }

    fn slowest(&self, sync: &BTreeSet<i64>) -> Result<i64> {
        let lumps = sync.iter().map(|&start| Ok(self.lump(sync, start)?.most));
        Ok(lumps
            .collect::<Result<Vec<i64>>>()?
            .into_iter()
            .max()
            .unwrap_or(0))
    }

    /// The branch targets, the joins and the instructions after a conditional branch.
    fn block_starts(&self) -> BTreeSet<i64> {
        let insns = self.leaf.insns.values();
        let branches = insns.filter(|insn| insn.target.is_some());
        let after_branches = branches.flat_map(|insn| self.leaf.successors(insn.addr));
        let joins = self.leaf.insns.keys().copied();
        let joins = joins.filter(|&address| self.leaf.predecessors(address).count() > 1);
        let starts = after_branches.chain(joins);
        starts.filter(|&address| self.may_sync(address)).collect()
    }

    fn may_sync(&self, address: i64) -> bool {
        address != self.leaf.entry && self.leaf.insns[&address].op != Op::Rts
    }

    /// The fewest points that keep every lump short, at block starts where that is enough.
    fn suggestion(&self) -> Result<Option<BTreeSet<i64>>> {
        let heads = self.leaf.loops.iter().map(|&(head, _)| head);
        let required: BTreeSet<i64> = heads.chain([self.leaf.entry]).collect();
        let starts = self.block_starts();
        let mut sync = required.clone();
        while self.slowest(&sync)? > MOST_CLOCKS {
            let mut best = None;
            for &address in self.leaf.insns.keys() {
                if !self.may_sync(address) || !sync.insert(address) {
                    continue;
                }
                let slowest = self.slowest(&sync)?;
                sync.remove(&address);
                let rank = (
                    slowest > MOST_CLOCKS,
                    !starts.contains(&address),
                    slowest,
                    address,
                );
                best = Some(best.map_or(rank, |best: (bool, bool, i64, i64)| best.min(rank)));
            }
            let Some((.., address)) = best else {
                return Ok(None);
            };
            sync.insert(address);
        }
        let mut removable: Vec<i64> = sync.difference(&required).copied().collect();
        removable.sort_by_key(|&address| (starts.contains(&address), -address));
        for address in removable {
            sync.remove(&address);
            if self.slowest(&sync)? > MOST_CLOCKS {
                sync.insert(address);
            }
        }
        Ok(Some(sync))
    }

    fn print_lumps(&self, sync: &BTreeSet<i64>) -> Result<()> {
        let mut all_short = true;
        for &start in sync {
            let lump = self.lump(sync, start)?;
            let last = lump.slowest.last().unwrap_or(&start);
            println!(
                "\nlump {start:06X}..{last:06X} instructions={} min={} max={}",
                lump.slowest.len(),
                lump.least,
                lump.most
            );
            if lump.most > MOST_CLOCKS {
                all_short = false;
                println!(
                    "TOO LONG lump {start:06X}..{last:06X} max={} limit={MOST_CLOCKS}",
                    lump.most
                );
            }
        }
        println!("{}", if all_short { "\nOK" } else { "" });
        Ok(())
    }
}

fn list<'a>(addresses: impl IntoIterator<Item = &'a i64>) -> String {
    let addresses = addresses.into_iter();
    let text: Vec<String> = addresses.map(|address| format!("{address:06X}")).collect();
    text.join(",")
}

fn or_none(text: String) -> String {
    if text.is_empty() {
        "-".to_string()
    } else {
        text
    }
}

pub fn print(code: &Code, program: &Program, entry: i64, listed: &[i64]) -> Result<()> {
    let leaf = Leaf::new(entry, &code.functions[&entry]);
    let mut clocks = BTreeMap::new();
    for (address, cost) in program.function_body(&program.functions()[&entry])?.costs {
        ensure!(
            !cost.extra || cost.max_extra.is_some(),
            "instruction {address:06X} has a data-dependent extra this tool cannot bound; make it a sync point"
        );
        let bound = cost.max_extra.unwrap_or(0);
        let (least_extra, most_extra) = if cost.extra {
            extra(&leaf.insns[&address], bound)
        } else {
            (0, 0)
        };
        let base = cost.cost;
        clocks.insert(
            address,
            Clocks {
                base,
                least_extra,
                most_extra,
            },
        );
    }
    let points = Points { leaf, clocks };
    let names = function_names()?;
    println!(
        "{entry:06X} {}",
        names.get(&entry).map_or("-", String::as_str)
    );
    let plus = if listed.is_empty() { "" } else { " plus " };
    println!("sync=entry {entry:06X}{plus}{}\n", list(listed));
    println!("{:<6} {:<32} {:>6} extra", "ADDR", "instruction", "base");
    for (address, insn) in points.leaf.insns {
        let Clocks {
            base,
            least_extra,
            most_extra,
        } = points.clocks[address];
        let extra = if least_extra == most_extra {
            format!("{least_extra:+}")
        } else {
            format!("{least_extra:+}..{most_extra:+}")
        };
        println!(
            "{address:06X} {:<32} {base:>6} {extra}",
            listing::text(insn)
        );
    }
    let heads: BTreeSet<i64> = points.leaf.loops.iter().map(|&(head, _)| head).collect();
    println!(
        "\nloop heads (a sync point is required in every cycle): {}",
        or_none(list(&heads))
    );
    println!(
        "natural sync points (block starts: branch targets, joins and the instruction after a conditional branch): {}",
        or_none(list(&points.block_starts()))
    );
    let suggestion = points.suggestion()?;
    let mut sync: BTreeSet<i64> = listed.iter().copied().chain([entry]).collect();
    match suggestion {
        None => println!("suggest: none found (an instruction alone exceeds the limit)"),
        Some(suggestion) => {
            let besides_entry = suggestion.iter().filter(|&&address| address != entry);
            println!("suggest sync={}", list(besides_entry));
            if listed.is_empty() {
                println!("lumps below use the suggested set");
                sync = suggestion;
            }
        }
    }
    points.print_lumps(&sync)
}
