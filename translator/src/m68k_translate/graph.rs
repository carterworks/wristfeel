use crate::text::{Error, hex06};
use std::collections::BTreeMap;

use crate::functions::Function;
use crate::m68k_core::{Flow as Control, Op};

use crate::m68k_translate::program::{Program, mask, masked_target, writes_sr};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallTarget {
    Direct(i64),
    Indirect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallSite {
    pub site: i64,
    pub target: CallTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitKind {
    Tail,
    Jump,
    Return(Op),
    Trap,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exit {
    pub site: i64,
    pub kind: ExitKind,
    pub target: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FunctionGraph {
    /// The instructions inside the function that each one continues at.
    pub edges: Vec<(i64, Vec<i64>)>,
    pub calls: Vec<CallSite>,
    pub exits: Vec<Exit>,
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
        for (&addr, insn) in insns.iter() {
            let next_addr = addr + i64::from(insn.length);
            let mut successors = Vec::new();
            match insn.flow {
                Control::Next | Control::Cond => {
                    if insns.contains_key(&next_addr) {
                        successors.push(next_addr);
                    } else {
                        graph.exits.push(self.leave_to(addr, next_addr));
                    }
                    if insn.flow == Control::Cond {
                        let target = masked_target(insn)?;
                        if insns.contains_key(&target) {
                            successors.push(target);
                        } else {
                            graph.exits.push(self.leave_to(addr, target));
                        }
                    }
                }
                Control::Jump => {
                    let target = masked_target(insn)?;
                    if insns.contains_key(&target) {
                        successors.push(target);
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
                    graph.calls.push(CallSite { site: addr, target });
                    if insns.contains_key(&next_addr) {
                        successors.push(next_addr);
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

    /// Refuses an address where the original program must stay interruptible, or where a comparison
    /// could not tell which function it stopped in.
    pub fn check_deferred(&self, addresses: &[i64]) -> Result<(), Error> {
        let mut owners: BTreeMap<i64, usize> = BTreeMap::new();
        let mut refused: BTreeMap<i64, &str> = BTreeMap::new();
        for (&entry, function) in self.functions() {
            refused.insert(entry, "is a function entry");
            for insn in function.insns.values() {
                *owners.entry(insn.addr).or_default() += 1;
                if self.runs_from_ram(entry) {
                    refused.insert(insn.addr, "runs from RAM");
                }
                if writes_sr(insn) {
                    let next = insn.addr + i64::from(insn.length);
                    refused.insert(next, "follows a write to SR");
                }
            }
            for exit in self.function_graph(function)?.exits {
                if matches!(
                    exit.kind,
                    ExitKind::Trap | ExitKind::Stop | ExitKind::Return(Op::Rte | Op::Rtr)
                ) {
                    refused.insert(exit.site, "is an exception return, a trap or a stop");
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
}
