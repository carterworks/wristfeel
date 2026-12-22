//! Describes a state in which the rewrite did something else than the original.

use super::case::{Exit, ExitKind};
use super::cpu::{Class, Cpu};
use super::difference::{Difference, LONGEST_WAIT, Moment};
use super::machine::{FaultKind, Run, Stop};
use super::runner::Runner;
use super::state::{Parent, Token};

const MOST_READS_SHOWN: usize = 24;

impl Difference {
    /// The name that `ristar-dev verify` gives as the reason.
    pub fn reason(&self) -> String {
        let name = match self {
            Difference::SyncAddress { .. } => "sync_sequence",
            Difference::ExtraSync(_) => "extra_sync",
            Difference::MissingSync(_) => "missing_sync",
            Difference::Field(_, found) => {
                let class = match found.class {
                    Class::Flag => "flag",
                    Class::Other if found.field != "pc" => "cpu",
                    Class::Register | Class::Other => "register",
                };
                return format!("{class}_{}", found.field);
            }
            Difference::Time { .. } => "time",
            Difference::Ram(_) => "ram",
            Difference::LongWait { .. } => "lump",
            Difference::RewriteStopped(stop) => match stop {
                Stop::Fault => "candidate_fault",
                Stop::Trap(_) => "candidate_trap",
                Stop::TooManyInsns | Stop::TooManySyncs | Stop::TooManyBlocks => "candidate_budget",
                Stop::Endless | Stop::Left | Stop::Exit | Stop::Reached => "left_function",
            },
            Difference::ExtraRead(_) => "extra_read",
            Difference::ExitKind => "exit_kind",
            Difference::ExitTarget => "exit_target",
        };
        name.to_string()
    }
}

pub fn print(difference: &Difference, token: Token, runner: &mut Runner) {
    print_state(token, runner);
    print_difference(difference, runner);
    if let Difference::Ram(at) = difference {
        let ram = match at.index {
            Some(index) => runner.ram_at(token, index),
            None => [&runner.machine.original, &runner.machine.rewrite]
                .map(|run| run.ram.bytes().to_vec()),
        };
        print_ram(&ram);
    }
}

fn print_state(token: Token, runner: &Runner) {
    let kind = match token {
        Token::Generated(_) => "generated",
        Token::Directed { .. } => "directed",
        Token::Focused { .. } => "focused (a neighbour of a generated or writer state)",
    };
    println!(
        "state token={} (seed={}) {kind}",
        token.number(),
        runner.machine.seed
    );
    if let Token::Focused { parent, .. } = token {
        let kind = match parent {
            Parent::Generated(_) => "generated",
            Parent::ByHand { .. } => "writer directed",
        };
        println!("  parent {kind} state token={}", parent.token().number());
    }
    print_registers(&runner.start.cpu);
    let about = &runner.about;
    println!(
        "  state: boundary={} perturbed={} pointer_repairs={} mutation_rounds={} aliased={}",
        u8::from(token.is_boundary()),
        u8::from(token.is_perturbed()),
        about.repairs,
        about.mutations,
        u8::from(about.is_aliased)
    );
    print!("  RAM the original read (offset=value before the call):");
    for read in runner.reads.iter().take(MOST_READS_SHOWN) {
        let value = runner.start.ram.get(read.offset, read.size);
        let digits = usize::from(read.size) * 2;
        print!(" {:04X}={value:0digits$X}", read.offset);
    }
    println!(
        "{}",
        if runner.reads.len() > MOST_READS_SHOWN {
            " ..."
        } else {
            ""
        }
    );
}

fn print_registers(cpu: &Cpu) {
    for (start, letter, registers) in [
        ("  registers before:", 'd', cpu.d),
        ("                  ", 'a', cpu.a),
    ] {
        print!("{start}");
        for (index, value) in registers.iter().enumerate() {
            print!(" {letter}{index}={value:08X}");
        }
        println!();
    }
    println!(
        "  pc={:08X} sr={:04X} s={} imask={} irq={} usp={:08X} ccr={:04X} x={} n={} z={} v={} c={}",
        cpu.pc,
        cpu.sr(),
        cpu.s,
        cpu.imask,
        cpu.irq,
        cpu.usp,
        cpu.ccr(),
        cpu.x,
        cpu.n,
        cpu.z,
        cpu.v,
        cpu.c
    );
}

fn index(at: Moment) -> usize {
    at.index.unwrap_or(0)
}

/// Names a moment, after the line that locates a sync point.
fn moment(at: Moment, original: &Run) -> &'static str {
    match at.index {
        Some(index) => {
            println!("  record index {index} pc={:06X}", at.pc);
            "this sync point"
        }
        None if original.exit.kind == ExitKind::Return => "the return",
        None => "the exit",
    }
}

fn exit_name(exit: Exit) -> &'static str {
    match exit.kind {
        ExitKind::Return => "return",
        ExitKind::Jump => "jump",
        ExitKind::Fall => "fall",
        ExitKind::Computed => "computed",
        ExitKind::DivideByZero => "divide_by_zero",
    }
}

fn print_difference(difference: &Difference, runner: &Runner) {
    let (original, rewrite) = (&runner.machine.original, &runner.machine.rewrite);
    match difference {
        Difference::SyncAddress { at, rewrite } => println!(
            "  sync sequence differs at #{} original pc={:06X} candidate pc={rewrite:06X}",
            index(*at),
            at.pc
        ),
        Difference::ExtraSync(at) => {
            println!("  extra SYNC at #{} candidate pc={:06X}", index(*at), at.pc);
        }
        Difference::MissingSync(at) => {
            println!(
                "  missing SYNC at #{} original pc={:06X}",
                index(*at),
                at.pc
            );
        }
        Difference::Field(at, found) => {
            let at = moment(*at, original);
            let (field, one, other) = (&found.field, found.original, found.rewrite);
            print!("  first difference at {at}: ");
            match found.class {
                Class::Flag => println!("flag {field} original={one} candidate={other}"),
                Class::Other if field != "pc" => {
                    println!("cpu field {field} original={one:08X} candidate={other:08X}");
                }
                Class::Register | Class::Other => {
                    println!("register {field} original={one:08X} candidate={other:08X}");
                }
            }
        }
        Difference::Time {
            at,
            original: one,
            rewrite,
        } => {
            let at = moment(*at, original);
            println!("  first difference at {at}: time original={one} candidate={rewrite}");
        }
        Difference::Ram(at) => println!(
            "  first difference at {}: RAM differs",
            moment(*at, original)
        ),
        Difference::LongWait { from, to, clocks } => {
            println!(
                "  lump from {from:06X} to {to:06X} is {clocks} clocks, more than {LONGEST_WAIT}"
            );
        }
        Difference::RewriteStopped(stop) => print_stop(*stop, rewrite),
        Difference::ExtraRead(address) => println!(
            "  candidate read RAM at {address:08X}, a byte the original did not read in this state; read only what \
             the original reads"
        ),
        Difference::ExitKind | Difference::ExitTarget => println!(
            "  exit differs: original kind={} target={:06X} candidate kind={} target={:06X}",
            exit_name(original.exit),
            original.exit.target,
            exit_name(rewrite.exit),
            rewrite.exit.target
        ),
    }
}

fn print_stop(stop: Stop, rewrite: &Run) {
    match (stop, rewrite.fault) {
        (Stop::Fault, Some(fault)) => {
            let what = match fault.kind {
                FaultKind::Odd => "odd word/long address",
                FaultKind::WritesRom => "write to ROM",
                FaultKind::Outside => "address outside ROM/RAM",
            };
            println!(
                "  candidate access fault: {what} at {:08X} (the original state is valid)",
                fault.address
            );
        }
        (Stop::Trap(pc), _) => println!("  candidate trapped at {pc:06X}"),
        (Stop::TooManyInsns | Stop::TooManySyncs | Stop::TooManyBlocks, _) => println!(
            "  candidate exceeded the instruction, sync or perturbation budget (the original stayed within them)"
        ),
        (Stop::Fault | Stop::Endless | Stop::Left | Stop::Exit | Stop::Reached, _) => {
            println!("  candidate left the function");
        }
    }
}

fn print_ram([original, rewrite]: &[Vec<u8>; 2]) {
    let mut pairs = original.iter().zip(rewrite).enumerate();
    match pairs.find(|(_, (one, other))| one != other) {
        Some((offset, (one, other))) => {
            println!(
                "  first difference: ram[0x{offset:04X}] original={one:02X} candidate={other:02X}"
            );
        }
        None => println!("  first difference: the RAM hashes differ but the bytes are equal"),
    }
}
