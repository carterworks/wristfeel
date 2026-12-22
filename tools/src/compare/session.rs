//! Goes through all the states of one function: the directed ones, random ones, and neighbours of those that took
//! edges which too few others take.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::BufReader;
use std::rc::Rc;

use anyhow::{Context, Result, ensure};

use super::case::Case;
use super::coverage::Coverage;
use super::hooks::Function;
use super::machine::{MOST_INSNS, MOST_SYNCS, Stop};
use super::report;
use super::runner::{Invalid, Outcome, Runner};
use super::state::{Parent, Token};
use super::trace::Pins;
use super::watchdog;

const ROM: &str = "rom/ristar.md";
/// An edge needs one state in this many of those asked for, but at least two.
const EDGE_SHARE: usize = 1000;
const ATTEMPTS_FOR_EACH: usize = 8;
const FOCUSED_FOR_EACH: usize = 64;
const MOST_SHOWN: usize = 10;

pub struct Session {
    pub runner: Runner,
    pub coverage: Coverage,
    states: usize,
    least_states: usize,
    invalid: BTreeMap<&'static str, usize>,
    endless_shown: usize,
    directed: usize,
    generated: Generated,
    focused: Focused,
}

#[derive(Default)]
struct Generated {
    attempts: usize,
    valid: usize,
    boundary: usize,
    perturbed: usize,
    repaired: usize,
    aliased: usize,
}

#[derive(Default)]
struct Focused {
    attempts: usize,
    valid: usize,
    by_hand: usize,
    pins: HashMap<(usize, u64), Option<Rc<Pins>>>,
}

/// Compares the two functions as the program's arguments say, and returns whether they do the same.
pub fn run(functions: [Function; 2]) -> Result<bool> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [case, seed, states] = &arguments[..] else {
        anyhow::bail!("usage: CASE SEED STATES");
    };
    let case: Case = serde_json::from_reader(BufReader::new(File::open(case)?))?;
    let states: usize = states.parse()?;
    ensure!(states > 0, "no states to run");
    let rom = fs::read(ROM).context(ROM)?;
    let runner = Runner::new(case, rom, seed.parse()?, functions);
    let least_states = (states / EDGE_SHARE).max(2);
    let mut session = Session {
        coverage: Coverage::new(Rc::clone(&runner.case), least_states),
        runner,
        states,
        least_states,
        invalid: BTreeMap::new(),
        endless_shown: 0,
        directed: 0,
        generated: Generated::default(),
        focused: Focused::default(),
    };
    watchdog::start();
    let result = session.run();
    match &result {
        Ok(covered) => println!("RESULT PASS status=PASS {covered}"),
        Err(reason) => println!("RESULT FAIL status=FAIL reason={reason}"),
    }
    Ok(result.is_ok())
}

impl Invalid {
    pub fn name(self) -> &'static str {
        match self {
            Invalid::Fault => "faults",
            Invalid::Trap => "traps",
            Invalid::TooLong(_) => "budget",
            Invalid::Left => "left",
            Invalid::WhilePerturbed => "perturbed_faults",
            Invalid::Endless => "no_return",
        }
    }
}

impl Session {
    /// Returns what was covered, or the reason why the rewrite is refused.
    fn run(&mut self) -> Result<String, String> {
        self.run_directed()?;
        self.run_generated()?;
        if self.generated.valid == self.states {
            for edge in 0..self.runner.case.edges.len() {
                self.run_focused(edge)?;
            }
        }
        self.report_states();
        if self.generated.valid < self.states {
            println!(
                "only {} valid generated states after {} attempts (cap {ATTEMPTS_FOR_EACH} per wanted state)",
                self.generated.valid, self.generated.attempts
            );
            return Err("not_enough_valid_states".to_string());
        }
        let covered = self.coverage.report()?;
        self.coverage.report_perturbed()?;
        self.coverage.report_counters();
        let case = &self.runner.case;
        Ok(format!(
            "valid={} insns={} insns_total={} edges={} edges_total={} rarest_edge={}",
            self.generated.valid,
            covered.insns,
            case.insns.len(),
            covered.edges,
            case.edges.len(),
            covered.rarest_edge
        ))
    }

    /// Compares the two from one state. Returns why the state is of no use, if it is not, and the reason if they
    /// differ.
    pub fn try_state(
        &mut self,
        token: Token,
        pins: Option<&Pins>,
    ) -> Result<Option<Invalid>, String> {
        match self.runner.compare(token, pins) {
            Outcome::Same => {
                self.directed += usize::from(matches!(token, Token::Directed { .. }));
                self.coverage.add(token, &self.runner);
                Ok(None)
            }
            Outcome::Invalid(why) => {
                *self.invalid.entry(why.name()).or_default() += 1;
                self.show_endless(token, why);
                Ok(Some(why))
            }
            Outcome::Different(difference) => {
                report::print(&difference, token, &mut self.runner);
                Err(difference.reason())
            }
        }
    }

    fn show_endless(&mut self, token: Token, why: Invalid) {
        let how = match why {
            Invalid::Endless => {
                let (head, steps) = self.runner.machine.cycle();
                format!(
                    ": loop head {head:06X} came back with the same registers, flags and RAM after {steps} back edges"
                )
            }
            Invalid::TooLong(Stop::TooManySyncs) => format!(" within {MOST_SYNCS} sync points"),
            Invalid::TooLong(_) => format!(" within {MOST_INSNS} instructions"),
            Invalid::Fault | Invalid::Trap | Invalid::Left | Invalid::WhilePerturbed => return,
        };
        self.endless_shown += 1;
        if self.endless_shown <= MOST_SHOWN {
            let state = token.number();
            println!("original does not return (state {state}){how}; discarded, not compared");
        }
    }

    fn run_generated(&mut self) -> Result<(), String> {
        while self.generated.valid < self.states
            && self.generated.attempts < self.states * ATTEMPTS_FOR_EACH
        {
            let token = Token::Generated(self.generated.attempts as u64);
            self.generated.attempts += 1;
            if self.try_state(token, None)?.is_some() {
                continue;
            }
            let about = &self.runner.about;
            self.generated.valid += 1;
            self.generated.boundary += usize::from(token.is_boundary());
            self.generated.perturbed += usize::from(token.is_perturbed());
            self.generated.repaired += usize::from(about.repairs > 0);
            self.generated.aliased += usize::from(about.is_aliased);
        }
        Ok(())
    }

    /// Draws neighbours of the states that took `edge`, until enough states take it.
    fn run_focused(&mut self, edge: usize) -> Result<(), String> {
        let ways = &self.coverage.ways[edge];
        let (drawn, by_hand) = (ways.generated.clone(), ways.by_hand.clone());
        let parents: Vec<Parent> = drawn.iter().chain(&by_hand).copied().collect();
        for tries in 0..self.least_states * FOCUSED_FOR_EACH {
            let has_enough_states = self.coverage.has_enough_states(edge);
            let is_done = has_enough_states && self.coverage.has_enough_roots(edge);
            // Even when it cannot get enough roots, since a wrong rewrite may still differ.
            if is_done || parents.is_empty() || self.focused.attempts >= self.states / 2 + 1000 {
                break;
            }
            let parent = if has_enough_states && self.coverage.wants_line(edge) {
                by_hand[tries % by_hand.len()]
            } else {
                parents[tries % parents.len()]
            };
            let Some(pins) = self.pins(edge, parent) else {
                continue;
            };
            let token = Token::Focused {
                parent,
                attempt: self.focused.attempts as u64,
            };
            self.focused.attempts += 1;
            if self.try_state(token, Some(&pins))?.is_none() {
                self.focused.valid += 1;
                self.focused.by_hand += usize::from(matches!(parent, Parent::ByHand { .. }));
            }
        }
        Ok(())
    }

    /// The inputs that led `parent` along `edge`; none if it only does so when perturbed, or after too long a way.
    fn pins(&mut self, edge: usize, parent: Parent) -> Option<Rc<Pins>> {
        let token = parent.token();
        let key = (edge, token.number());
        if let Some(pins) = self.focused.pins.get(&key) {
            return pins.clone();
        }
        let runner = &mut self.runner;
        // It could be compared before, and it is the same each time.
        let mut result = runner.prepare(token, None);
        if result.is_ok() {
            runner.machine.trace.start_until(edge);
            result = runner.probe();
            runner.machine.trace.stop();
        }
        let trace = &runner.machine.trace;
        let is_usable = result.is_ok() && trace.is_complete();
        let pins = is_usable
            .then(|| Rc::new(trace.pins(&runner.case, runner.start.cpu, &runner.start.ram)));
        self.focused.pins.insert(key, pins.clone());
        pins
    }

    fn report_states(&self) {
        let slots: usize = self
            .coverage
            .ways
            .iter()
            .map(|ways| ways.by_hand.len())
            .sum();
        println!(
            "focused states from writer parents={} of {} (writer parent slots over the edges: {slots})",
            self.focused.by_hand, self.focused.valid
        );
        let usable: Vec<&Rc<Pins>> = self.focused.pins.values().flatten().collect();
        let mean = |total: usize| total as f64 / usable.len().max(1) as f64;
        println!(
            "focus parents usable={} without an unperturbed traced path to the edge={}; pinned per usable parent: \
             register bytes={:.1} of 64, read bytes={:.1}",
            usable.len(),
            self.focused.pins.len() - usable.len(),
            mean(
                usable
                    .iter()
                    .map(|pins| pins.registers.count_ones() as usize)
                    .sum()
            ),
            mean(usable.iter().map(|pins| pins.bytes.len()).sum())
        );
        let invalid: Vec<String> = self
            .invalid
            .iter()
            .map(|(name, count)| format!("{name}={count}"))
            .collect();
        println!(
            "states generated_valid={} directed_valid={} invalid={} attempts={} ({})",
            self.generated.valid,
            self.directed,
            self.invalid.values().sum::<usize>(),
            self.generated.attempts,
            invalid.join(" ")
        );
        println!(
            "generated: boundary={} perturbed_at_sync={} pointer_repaired={} aliased={} pool={} focused={} \
             focus_attempts={}",
            self.generated.boundary,
            self.generated.perturbed,
            self.generated.repaired,
            self.generated.aliased,
            self.runner.case.pool.len(),
            self.focused.valid,
            self.focused.attempts
        );
    }
}
