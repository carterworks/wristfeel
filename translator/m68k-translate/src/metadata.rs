//! The function graph and `functions.json`, the metadata half of
//! `tools/m68k/program.py` (`function_graph`, `metadata_item`, `metadata`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use m68k_analysis::Function;
use m68k_analysis::deferral::{DeferralEdge, DeferralExit, DeferralFunction, DeferralInstruction};
use m68k_core::{Flow as Control, Op, base_cost};

use crate::error::TranslateError;
use crate::program::{
    HardwareAccess, InstructionCost, Program, hardware_access, mask, masked_target, writes_sr,
};

/// The kind of an edge between two instructions of one body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeKind {
    /// To the next instruction in memory.
    Fall,
    /// A branch or jump forward.
    Branch,
    /// A branch or jump to the same or an earlier address.
    LoopBack,
}

impl EdgeKind {
    /// The Python string: `"fall"`, `"branch"` or `"loop-back"`.
    pub fn name(self) -> &'static str {
        match self {
            EdgeKind::Fall => "fall",
            EdgeKind::Branch => "branch",
            EdgeKind::LoopBack => "loop-back",
        }
    }
}

/// Where a call goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallTarget {
    /// A static target, masked.
    Direct(i64),
    /// A computed target (`"indirect"`).
    Indirect,
}

/// A call made by a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallSite {
    /// The calling instruction.
    pub site: i64,
    /// The callee.
    pub target: CallTarget,
    /// The return address, masked.
    pub return_addr: i64,
}

/// How control leaves a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitKind {
    /// A transfer to another translated entry.
    Tail,
    /// A transfer dispatched through `m68k_jump`, or a computed jump.
    Jump,
    /// A return instruction, named by its operation (`rts`, `rtr`, `rte`).
    Return(Op),
    /// A trap or illegal instruction.
    Trap,
    /// `stop`.
    Stop,
}

impl ExitKind {
    /// The Python string.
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

/// An exit of a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exit {
    /// The exiting instruction.
    pub site: i64,
    /// How it leaves.
    pub kind: ExitKind,
    /// The masked target of a static transfer.
    pub target: Option<i64>,
}

/// Instructions, intra-function edges, calls and exits of one body
/// (`function_graph`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FunctionGraph {
    /// Every instruction with its successors in the body, in body order.
    pub edges: Vec<(i64, Vec<(EdgeKind, i64)>)>,
    /// Every call, in body order.
    pub calls: Vec<CallSite>,
    /// Every exit, in body order.
    pub exits: Vec<Exit>,
}

/// One instruction of `functions.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstructionMetadata {
    /// Its address.
    pub address: i64,
    /// Its cost.
    pub cost: InstructionCost,
    /// Whether it may touch hardware.
    pub hardware: HardwareAccess,
    /// Whether it writes SR.
    pub writes_sr: bool,
}

/// One edge of `functions.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    /// Source instruction.
    pub from: i64,
    /// Destination instruction.
    pub to: i64,
    /// Edge kind.
    pub kind: EdgeKind,
}

/// One function of `functions.json` (`metadata_item`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionMetadata {
    /// Entry address.
    pub address: i64,
    /// End of the last instruction, masked.
    pub end: i64,
    /// Total instruction bytes.
    pub bytes: i64,
    /// Every instruction.
    pub instructions: Vec<InstructionMetadata>,
    /// Every edge, by source address.
    pub edges: Vec<Edge>,
    /// Every call.
    pub calls: Vec<CallSite>,
    /// Every exit.
    pub exits: Vec<Exit>,
    /// The strongest hardware verdict of the instructions.
    pub hardware: HardwareAccess,
    /// Whether any instruction writes SR.
    pub writes_sr: bool,
    /// How many other functions share an instruction with this one.
    pub shared: usize,
    /// Whether the function lives in a RAM segment.
    pub ram: bool,
}

impl FunctionMetadata {
    /// Appends the function as `json.dumps(..., separators=(",", ":"))`
    /// writes it.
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

    /// The parts of the function the deferral checks read.
    pub fn to_deferral(&self) -> DeferralFunction {
        DeferralFunction {
            address: self.address,
            ram: self.ram,
            instructions: self
                .instructions
                .iter()
                .map(|insn| DeferralInstruction {
                    address: insn.address,
                    writes_sr: insn.writes_sr,
                    hardware: insn.hardware.name().to_string(),
                })
                .collect(),
            edges: self
                .edges
                .iter()
                .map(|edge| DeferralEdge {
                    from: edge.from,
                    to: edge.to,
                    kind: edge.kind.name().to_string(),
                })
                .collect(),
            exits: self
                .exits
                .iter()
                .map(|exit| DeferralExit {
                    site: exit.site,
                    kind: exit.kind.name().to_string(),
                })
                .collect(),
        }
    }
}

/// The text of `functions.json` for `functions`, with its final newline.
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

    /// The graph of `function` (`function_graph`).
    ///
    /// # Errors
    ///
    /// A `TypeError` for a conditional branch or jump without a target,
    /// which the decoder never produces.
    pub fn function_graph(&self, function: &Function) -> Result<FunctionGraph, TranslateError> {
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

    /// The entries of the functions holding each instruction, in function
    /// order (`_owners`).
    pub fn owners(&self) -> BTreeMap<i64, Vec<i64>> {
        let mut owners: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for (&entry, function) in self.functions().iter() {
            for &addr in function.insns.keys() {
                owners.entry(addr).or_default().push(entry);
            }
        }
        owners
    }

    /// The `functions.json` item of the function at `entry`
    /// (`metadata_item`), sharing counted through `owners`.
    ///
    /// # Errors
    ///
    /// A `KeyError` when `entry` is not a function, and the errors of
    /// [`Program::function_graph`] and `base_cost`.
    pub fn metadata_item(
        &self,
        entry: i64,
        owners: &BTreeMap<i64, Vec<i64>>,
    ) -> Result<FunctionMetadata, TranslateError> {
        let function = self.functions().get(&entry).ok_or_else(|| {
            TranslateError::new(crate::error::ErrorKind::KeyError, entry.to_string())
        })?;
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
            bytes: function.insn_lengths.values().sum(),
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

    /// Every function's `functions.json` item, by ascending entry
    /// (`metadata()["functions"]`).
    ///
    /// # Errors
    ///
    /// The errors of [`Program::metadata_item`].
    pub fn metadata(&self) -> Result<Vec<FunctionMetadata>, TranslateError> {
        use rayon::prelude::*;
        let owners = self.owners();
        let entries: Vec<i64> = self.functions().sorted_keys().copied().collect();
        entries
            .par_iter()
            .map(|&entry| self.metadata_item(entry, &owners))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::tests::{program_of, rom_with};

    #[test]
    fn graph_lists_edges_calls_and_exits() {
        // 0200: bsr 0210; beq 0200; jmp $00F000; 0210: rts
        let image = rom_with(&[
            (0x200, &[0x6100, 0x000E, 0x67FA, 0x4EF9, 0x0000, 0xF000]),
            (0x210, &[0x4E75]),
        ]);
        let program = program_of(image, &[]);

        let graph = program
            .function_graph(
                program
                    .functions()
                    .get(&0x200)
                    .expect("a function at 0x200"),
            )
            .expect("a valid body");

        assert_eq!(
            graph.edges,
            [
                (0x200, vec![(EdgeKind::Fall, 0x204)]),
                (
                    0x204,
                    vec![(EdgeKind::Fall, 0x206), (EdgeKind::LoopBack, 0x200)]
                ),
                (0x206, vec![]),
            ]
        );
        assert_eq!(
            graph.calls,
            [CallSite {
                site: 0x200,
                target: CallTarget::Direct(0x210),
                return_addr: 0x204
            }]
        );
        assert_eq!(
            graph.exits,
            [Exit {
                site: 0x206,
                kind: ExitKind::Jump,
                target: Some(0xF000)
            }]
        );
    }

    #[test]
    fn metadata_serializes_like_python_json() {
        let image = rom_with(&[(0x200, &[0x4E71, 0x4E75])]);
        let program = program_of(image, &[]);
        let owners = program.owners();

        let item = program.metadata_item(0x200, &owners).expect("a function");
        let text = metadata_json(&[item]);

        assert_eq!(
            text,
            "{\"functions\":[{\"address\":512,\"end\":516,\"bytes\":4,\"instructions\":[\
             {\"address\":512,\"cost\":28,\"extra\":false,\"max_extra\":0,\"hardware\":\"no\",\
             \"writes_sr\":false},{\"address\":514,\"cost\":112,\"extra\":false,\"max_extra\":0,\
             \"hardware\":\"no\",\"writes_sr\":false}],\"edges\":[{\"from\":512,\"to\":514,\
             \"kind\":\"fall\"}],\"calls\":[],\"exits\":[{\"site\":514,\"kind\":\"rts\"}],\
             \"hardware\":\"no\",\"writes_sr\":false,\"shared\":0,\"ram\":false}]}\n"
        );
    }

    #[test]
    fn deferral_view_keeps_names() {
        let image = rom_with(&[(0x200, &[0x4E73])]);
        let program = program_of(image, &[]);
        let item = program
            .metadata_item(0x200, &program.owners())
            .expect("a function");

        let deferral = item.to_deferral();

        assert_eq!(deferral.exits[0].kind, "rte");
        assert!(deferral.instructions[0].writes_sr);
        assert_eq!(EdgeKind::LoopBack.name(), "loop-back");
    }
}
