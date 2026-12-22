//! Runs the original and the rewrite from one starting state.

use std::rc::Rc;

use super::case::{Case, ExitKind};
use super::cpu::Cpu;
use super::difference::{Difference, difference, long_wait};
use super::hooks::{Function, call};
use super::machine::{Machine, Read, Side, Stop};
use super::prepare::About;
use super::ram::Ram;
use super::state::{Start, Token};
use super::trace::Pins;
use super::watchdog;

/// Why a state is of no use: the original cannot run from it.
#[derive(Clone, Copy, PartialEq)]
pub enum Invalid {
    Fault,
    Trap,
    TooLong(Stop),
    Left,
    WhilePerturbed,
    Endless,
}

pub enum Outcome {
    Same,
    Invalid(Invalid),
    Different(Difference),
}

pub struct Runner {
    pub case: Rc<Case>,
    pub machine: Machine,
    original: Function,
    rewrite: Function,
    pub start: Start,
    /// What the last run left.
    pub cpu: Box<Cpu>,
    pub about: About,
    /// What the original reads from this state.
    pub reads: Vec<Read>,
    pub is_reads_cut_short: bool,
}

impl Runner {
    pub fn new(case: Case, rom: Vec<u8>, seed: u64, functions: [Function; 2]) -> Runner {
        let case = Rc::new(case);
        let [original, rewrite] = functions;
        Runner {
            machine: Machine::new(Rc::clone(&case), rom, seed),
            case,
            original,
            rewrite,
            start: Start {
                cpu: Cpu::default(),
                ram: Ram::new(seed),
            },
            cpu: Box::default(),
            about: About::default(),
            reads: Vec::new(),
            is_reads_cut_short: false,
        }
    }

    /// Runs one side from the start; any way out that the original has is fine.
    pub fn run(&mut self, side: Side) -> Result<(), Stop> {
        self.machine.start(side, &self.start.ram);
        *self.cpu = self.start.cpu;
        let function = match side {
            Side::Original => self.original,
            Side::Rewrite => self.rewrite,
        };
        watchdog::running(side);
        let result = call(&mut self.machine, function, &mut self.cpu);
        watchdog::idle();
        match result {
            Err(Stop::Exit) => Ok(()),
            result => result,
        }
    }

    /// Runs the original to see what it reads.
    pub fn probe(&mut self) -> Result<(), Stop> {
        self.machine.log_reads(true);
        let result = self.run(Side::Original);
        self.machine.log_reads(false);
        result
    }

    /// Runs both sides from the state and compares them.
    pub fn compare(&mut self, token: Token, pins: Option<&Pins>) -> Outcome {
        watchdog::state(token.number());
        if let Err(stop) = self.prepare(token, pins) {
            return Outcome::Invalid(self.invalid(stop));
        }
        self.perturb(token);
        let result = self.run_both(token);
        self.machine.perturb(None);
        result
    }

    fn perturb(&mut self, token: Token) {
        let reads = token
            .is_perturbed()
            .then(|| (token.number(), self.reads.clone()));
        self.machine.perturb(reads);
    }

    fn run_both(&mut self, token: Token) -> Outcome {
        self.machine.expect_reads_of_original();
        if let Err(stop) = self.run(Side::Original) {
            return Outcome::Invalid(if token.is_perturbed() {
                Invalid::WhilePerturbed
            } else {
                self.invalid(stop)
            });
        }
        self.machine.original.cpu = *self.cpu;
        self.machine.original.ram.copy_from(&self.machine.ram);
        if let Some(wait) = long_wait(&self.machine.original) {
            return Outcome::Different(wait);
        }
        if let Err(stop) = self.run(Side::Rewrite) {
            return Outcome::Different(Difference::RewriteStopped(stop));
        }
        self.machine.rewrite.cpu = *self.cpu;
        self.machine.rewrite.ram.copy_from(&self.machine.ram);
        match difference(&self.machine.original, &self.machine.rewrite) {
            Some(difference) => Outcome::Different(difference),
            None => Outcome::Same,
        }
    }

    fn invalid(&self, stop: Stop) -> Invalid {
        match stop {
            Stop::Fault => Invalid::Fault,
            Stop::Trap(_) => Invalid::Trap,
            Stop::Endless => Invalid::Endless,
            Stop::TooManyInsns | Stop::TooManySyncs | Stop::TooManyBlocks => Invalid::TooLong(stop),
            Stop::Left | Stop::Exit | Stop::Reached => Invalid::Left,
        }
    }

    /// The RAM of both sides at the `index`th sync point of a state just compared.
    pub fn ram_at(&mut self, token: Token, index: usize) -> [Vec<u8>; 2] {
        self.perturb(token);
        self.machine.stop_at_sync(Some(index));
        let ram = [Side::Original, Side::Rewrite].map(|side| {
            // It stops there, as it did before.
            let _ = self.run(side);
            self.machine.ram.bytes().to_vec()
        });
        self.machine.stop_at_sync(None);
        self.machine.perturb(None);
        ram
    }

    /// Whether the original trapped at a divide.
    pub fn divided_by_zero(&self) -> Option<u32> {
        let exit = self.machine.original.exit;
        (exit.kind == ExitKind::DivideByZero).then_some(exit.site)
    }

    /// Whether the state was perturbed at only some of its sync points, or only some of what it read.
    pub fn is_perturbed_in_part(&self, token: Token) -> bool {
        let in_part = self.machine.original.is_perturbed_in_part || self.is_reads_cut_short;
        token.is_perturbed() && in_part
    }

    pub fn why_in_part(&self) -> &'static str {
        if self.machine.original.is_perturbed_in_part {
            "its later sync points were past the perturbation budget"
        } else {
            "it read more addresses than the perturbation set holds"
        }
    }
}
