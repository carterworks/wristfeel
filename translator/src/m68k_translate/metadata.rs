use crate::text::{Error, hex06};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::functions::Function;
use crate::m68k_core::{Flow as Control, Op, base_cost};

use crate::m68k_translate::program::{
    HardwareAccess, InstructionCost, Program, hardware_access, mask, masked_target, writes_sr,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeKind {
    Fall,
    Branch,
    LoopBack,
}

impl EdgeKind {
    pub fn name(self) -> &'static str {
        match self {
            EdgeKind::Fall => "fall",
            EdgeKind::Branch => "branch",
            EdgeKind::LoopBack => "loop-back",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallTarget {
    Direct(i64),
    Indirect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallSite {
    pub site: i64,
    pub target: CallTarget,
    pub return_addr: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitKind {
    Tail,
    Jump,
    Return(Op),
    Trap,
    Stop,
}

impl ExitKind {
    pub fn name(self) -> &'static str {
        match self {
            ExitKind::Tail => "tail",
            ExitKind::Jump => "jump",
            ExitKind::Return(op) => op.name(),
            ExitKind::Trap => "trap",
            ExitKind::Stop => "stop",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exit {
    pub site: i64,
    pub kind: ExitKind,
    pub target: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FunctionGraph {
    pub edges: Vec<(i64, Vec<(EdgeKind, i64)>)>,
    pub calls: Vec<CallSite>,
    pub exits: Vec<Exit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstructionMetadata {
    pub address: i64,
    pub cost: InstructionCost,
    pub hardware: HardwareAccess,
    pub writes_sr: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub from: i64,
    pub to: i64,
    pub kind: EdgeKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionMetadata {
    pub address: i64,
    pub end: i64,
    pub bytes: i64,
    pub instructions: Vec<InstructionMetadata>,
    pub edges: Vec<Edge>,
    pub calls: Vec<CallSite>,
    pub exits: Vec<Exit>,
    pub hardware: HardwareAccess,
    pub writes_sr: bool,
    pub shared: usize,
    pub ram: bool,
}

impl FunctionMetadata {
    pub fn write_json(&self, out: &mut String) {
        let _ = write!(
            out,
            "{{\"address\":{},\"end\":{},\"bytes\":{},\"instructions\":[",
            self.address, self.end, self.bytes
        );
        for (index, insn) in self.instructions.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let max_extra = insn
                .cost
                .max_extra
                .map_or_else(|| "null".to_string(), |value| value.to_string());
            let _ = write!(
                out,
                "{{\"address\":{},\"cost\":{},\"extra\":{},\"max_extra\":{max_extra},\
                 \"hardware\":\"{}\",\"writes_sr\":{}}}",
                insn.address,
                insn.cost.cost,
                insn.cost.extra,
                insn.hardware.name(),
                insn.writes_sr
            );
        }
        out.push_str("],\"edges\":[");
        for (index, edge) in self.edges.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "{{\"from\":{},\"to\":{},\"kind\":\"{}\"}}",
                edge.from,
                edge.to,
                edge.kind.name()
            );
        }
        out.push_str("],\"calls\":[");
        for (index, call) in self.calls.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let target = match call.target {
                CallTarget::Direct(target) => target.to_string(),
                CallTarget::Indirect => "\"indirect\"".to_string(),
            };
            let _ = write!(
                out,
                "{{\"site\":{},\"target\":{target},\"return\":{}}}",
                call.site, call.return_addr
            );
        }
        out.push_str("],\"exits\":[");
        for (index, exit) in self.exits.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "{{\"site\":{},\"kind\":\"{}\"",
                exit.site,
                exit.kind.name()
            );
            if let Some(target) = exit.target {
                let _ = write!(out, ",\"target\":{target}");
            }
            out.push('}');
        }
        let _ = write!(
            out,
            "],\"hardware\":\"{}\",\"writes_sr\":{},\"shared\":{},\"ram\":{}}}",
            self.hardware.name(),
            self.writes_sr,
            self.shared,
            self.ram
        );
    }
}

pub fn metadata_json(functions: &[FunctionMetadata]) -> String {
    let mut out = String::with_capacity(functions.len() * 2048);
    out.push_str("{\"functions\":[");
    for (index, function) in functions.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        function.write_json(&mut out);
    }
    out.push_str("]}\n");
    out
}

impl Program {
    fn leave_to(&self, site: i64, target: i64) -> Exit {
        let kind = if self.is_translated(target) {
            ExitKind::Tail
        } else {
            ExitKind::Jump
        };
        Exit {
            site,
            kind,
            target: Some(mask(target)),
        }
    }

    pub fn function_graph(&self, function: &Function) -> Result<FunctionGraph, Error> {
        let insns = &function.insns;
        let mut graph = FunctionGraph {
            edges: Vec::with_capacity(insns.len()),
            ..FunctionGraph::default()
        };
        let toward = |addr: i64, target: i64| {
            if target > addr {
                EdgeKind::Branch
            } else {
                EdgeKind::LoopBack
            }
        };
        for (&addr, insn) in insns.iter() {
            let next_addr = addr + i64::from(insn.length);
            let mut successors = Vec::new();
            match insn.flow {
                Control::Next | Control::Cond => {
                    if insns.contains_key(&next_addr) {
                        successors.push((EdgeKind::Fall, next_addr));
                    } else {
                        graph.exits.push(self.leave_to(addr, next_addr));
                    }
                    if insn.flow == Control::Cond {
                        let target = masked_target(insn)?;
                        if insns.contains_key(&target) {
                            successors.push((toward(addr, target), target));
                        } else {
                            graph.exits.push(self.leave_to(addr, target));
                        }
                    }
                }
                Control::Jump => {
                    let target = masked_target(insn)?;
                    if insns.contains_key(&target) {
                        successors.push((toward(addr, target), target));
                    } else {
                        graph.exits.push(self.leave_to(addr, target));
                    }
                }
                Control::Call | Control::Callind => {
                    let target = if insn.flow == Control::Call {
                        CallTarget::Direct(masked_target(insn)?)
                    } else {
                        CallTarget::Indirect
                    };
                    graph.calls.push(CallSite {
                        site: addr,
                        target,
                        return_addr: mask(next_addr),
                    });
                    if insns.contains_key(&next_addr) {
                        successors.push((EdgeKind::Fall, next_addr));
                    } else {
                        graph.exits.push(Exit {
                            site: addr,
                            kind: ExitKind::Tail,
                            target: Some(mask(next_addr)),
                        });
                    }
                }
                Control::Ret | Control::Rte => graph.exits.push(Exit {
                    site: addr,
                    kind: ExitKind::Return(insn.op),
                    target: None,
                }),
                Control::Trap | Control::Illegal => graph.exits.push(Exit {
                    site: addr,
                    kind: ExitKind::Trap,
                    target: None,
                }),
                Control::Stop => graph.exits.push(Exit {
                    site: addr,
                    kind: ExitKind::Stop,
                    target: None,
                }),
                Control::Jumpind => graph.exits.push(Exit {
                    site: addr,
                    kind: ExitKind::Jump,
                    target: None,
                }),
            }
            graph.edges.push((addr, successors));
        }
        Ok(graph)
    }

    pub fn owners(&self) -> BTreeMap<i64, Vec<i64>> {
        let mut owners: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for (&entry, function) in self.functions().iter() {
            for &addr in function.insns.keys() {
                owners.entry(addr).or_default().push(entry);
            }
        }
        owners
    }

    pub fn metadata_item(
        &self,
        entry: i64,
        owners: &BTreeMap<i64, Vec<i64>>,
    ) -> Result<FunctionMetadata, Error> {
        let function = self
            .functions()
            .get(&entry)
            .ok_or_else(|| Error::new(entry.to_string()))?;
        let graph = self.function_graph(function)?;
        let mut shared = BTreeSet::new();
        for addr in function.insns.keys() {
            if let Some(items) = owners.get(addr) {
                shared.extend(items.iter().copied().filter(|&item| item != entry));
            }
        }
        let mut instructions = Vec::with_capacity(function.insns.len());
        let mut function_hardware = HardwareAccess::No;
        let mut function_writes_sr = false;
        for (&addr, insn) in function.insns.iter() {
            let cost = match self.costs().get(&addr) {
                Some(&cost) => cost,
                None => InstructionCost {
                    cost: i64::from(base_cost(insn)?) * 7,
                    extra: false,
                    max_extra: Some(0),
                },
            };
            let hardware = hardware_access(insn);
            let sr = writes_sr(insn);
            if hardware == HardwareAccess::Yes
                || (hardware == HardwareAccess::Unknown && function_hardware == HardwareAccess::No)
            {
                function_hardware = hardware;
            }
            function_writes_sr = function_writes_sr || sr;
            instructions.push(InstructionMetadata {
                address: addr,
                cost,
                hardware,
                writes_sr: sr,
            });
        }
        let mut edges: Vec<(i64, Vec<(EdgeKind, i64)>)> = graph.edges;
        edges.sort_by_key(|(addr, _)| *addr);
        let last = function
            .insns
            .values()
            .next_back()
            .expect("a function has at least one instruction");
        let ram = self
            .analysis()
            .image
            .segment_of(entry)
            .is_some_and(|segment| segment.base != 0);
        Ok(FunctionMetadata {
            address: entry,
            end: mask(last.addr + i64::from(last.length)),
            bytes: function
                .insns
                .values()
                .map(|insn| i64::from(insn.length))
                .sum(),
            instructions,
            edges: edges
                .into_iter()
                .flat_map(|(from, successors)| {
                    successors
                        .into_iter()
                        .map(move |(kind, to)| Edge { from, to, kind })
                })
                .collect(),
            calls: graph.calls,
            exits: graph.exits,
            hardware: function_hardware,
            writes_sr: function_writes_sr,
            shared: shared.len(),
            ram,
        })
    }

    pub fn metadata(&self) -> Result<Vec<FunctionMetadata>, Error> {
        use rayon::prelude::*;
        let owners = self.owners();
        let entries: Vec<i64> = self.functions().keys().copied().collect();
        entries
            .par_iter()
            .map(|&entry| self.metadata_item(entry, &owners))
            .collect()
    }
}

/// Refuses an address where the original program must stay interruptible, or where a comparison
/// could not tell which function it stopped in.
pub fn check_deferred(functions: &[FunctionMetadata], addresses: &[i64]) -> Result<(), Error> {
    let mut owners: BTreeMap<i64, usize> = BTreeMap::new();
    let mut refused: BTreeMap<i64, &str> = BTreeMap::new();
    for function in functions {
        refused.insert(function.address, "is a function entry");
        for insn in &function.instructions {
            *owners.entry(insn.address).or_default() += 1;
            if function.ram {
                refused.insert(insn.address, "runs from RAM");
            }
        }
        for exit in &function.exits {
            if matches!(
                exit.kind,
                ExitKind::Trap | ExitKind::Stop | ExitKind::Return(Op::Rte | Op::Rtr)
            ) {
                refused.insert(exit.site, "is an exception return, a trap or a stop");
            }
        }
        for edge in &function.edges {
            let writes_sr =
                |insn: &InstructionMetadata| insn.address == edge.from && insn.writes_sr;
            if edge.kind == EdgeKind::Fall && function.instructions.iter().any(writes_sr) {
                refused.insert(edge.to, "follows a write to SR");
            }
        }
    }
    for address in addresses {
        let reason = match owners.get(address) {
            Some(1) => refused.get(address).copied(),
            Some(_) => Some("is shared by several functions"),
            None => Some("is not a translated instruction"),
        };
        if let Some(reason) = reason {
            return Err(Error::new(format!(
                "{} needs a sync point: it {reason}",
                hex06(*address)
            )));
        }
    }
    Ok(())
}
