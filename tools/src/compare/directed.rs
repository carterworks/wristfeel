//! Runs the directed states: those written by hand, the values callers load into counters, and the paired ones.

use std::collections::BTreeSet;

use super::case::{Counter, Source, State};
use super::runner::Invalid;
use super::session::Session;
use super::state::{COUNTER_CAP, Token};

const ATTEMPTS_FOR_EACH: usize = 8;
const PAIRED_ATTEMPTS: usize = 8;
const COUNTED_ATTEMPTS: u64 = 32;
const MOST_SHOWN: usize = 20;

/// What the perturbed states of a line written by hand did. Only those tell whether the rewrite keeps a value it
/// should read again.
#[derive(Clone, Default)]
struct Line {
    in_full: usize,
    in_part: usize,
    loops: BTreeSet<usize>,
    loops_in_full: BTreeSet<usize>,
}

/// The states for one value that a caller loads into a counter.
#[derive(Default)]
struct Counted {
    attempts: u64,
    plain: usize,
    /// The first attempt that worked both perturbed and not.
    perturbed: Option<u64>,
    is_in_part: bool,
    /// The loops that ran for longer than [`COUNTER_CAP`] both ways.
    above: BTreeSet<usize>,
    last_invalid: Option<Invalid>,
}

impl Session {
    pub fn run_directed(&mut self) -> Result<(), String> {
        let case = std::rc::Rc::clone(&self.runner.case);
        let mut by_hand = vec![Line::default(); case.by_hand.states.len()];
        let mut above = vec![BTreeSet::new(); case.counters.len()];
        let (mut in_part, mut impossible) = (0, 0);
        let first_counted = case.by_hand.states.len() * case.by_hand.repeats;
        let first_paired = first_counted + case.counted.len();
        for line in 0..first_paired + case.paired.len() {
            let result = match case.directed(line) {
                Some((Source::ByHand, _)) => {
                    self.run_by_hand(line, &mut by_hand[case.by_hand.line(line)])
                }
                Some((Source::Counted, state)) => self
                    .run_counted(line, line - first_counted, state, &mut above)
                    .map(|is_in_full| in_part += usize::from(!is_in_full)),
                Some((Source::Paired, _)) => self
                    .run_paired(line, line - first_paired, impossible < MOST_SHOWN)
                    .map(|is_possible| impossible += usize::from(!is_possible)),
                None => Ok(()),
            };
            result?;
        }
        println!(
            "directed tool lines={} infeasible={impossible} caller_counter_lines={}",
            case.paired.len(),
            case.counted.len()
        );
        for (index, line) in by_hand.iter().enumerate() {
            self.check_line(index + 1, line)?;
        }
        if in_part > 0 {
            println!(
                "{in_part} caller value line(s) could not be perturbed at every sync point and address; the \
                 function is refused rather than tested without it"
            );
            return Err("counter_line_perturb_budget".to_string());
        }
        for (counter, above) in case.counters.iter().zip(&above) {
            self.check_counter(counter, above)?;
        }
        Ok(())
    }

    /// A line written by hand states an input the game has, so it must run.
    fn run_by_hand(&mut self, line: usize, found: &mut Line) -> Result<(), String> {
        let case = std::rc::Rc::clone(&self.runner.case);
        // So that each line is tried perturbed even when only one state is wanted.
        let repeat = line / case.by_hand.states.len() % 2;
        let mut got = 0;
        for attempt in 0..case.variants * ATTEMPTS_FOR_EACH {
            if got == case.variants {
                break;
            }
            let token = Token::directed(line, (attempt ^ repeat) as u64);
            if self.try_directed(line, token)?.is_some() {
                continue;
            }
            got += 1;
            let entered: Vec<usize> = self
                .counted_loops()
                .filter(|index| self.is_entered(*index))
                .collect();
            found.loops.extend(&entered);
            if token.is_perturbed() && self.runner.is_perturbed_in_part(token) {
                found.in_part += 1;
            } else if token.is_perturbed() {
                found.in_full += 1;
                found.loops_in_full.extend(&entered);
            }
        }
        if got == 0 {
            println!("directed state line {line} never produced a valid state");
            return Err("directed_state_invalid".to_string());
        }
        Ok(())
    }

    fn try_directed(&mut self, line: usize, token: Token) -> Result<Option<Invalid>, String> {
        self.try_state(token, None)
            .map_err(|reason| format!("{reason} line={line}"))
    }

    fn counted_loops(&self) -> impl Iterator<Item = usize> {
        self.runner
            .case
            .counters
            .iter()
            .flat_map(|counter| counter.loops.iter().copied())
    }

    fn is_entered(&self, index: usize) -> bool {
        let case = &self.runner.case;
        self.runner.machine.original.reached[case.place(case.loops[index].head)]
    }

    /// Two values put together may be ones the original cannot run on. Then no state of the game has them either.
    fn run_paired(&mut self, line: usize, number: usize, is_shown: bool) -> Result<bool, String> {
        let wanted = self.runner.case.variants;
        let (mut got, mut attempts, mut last) = (0, 0, None);
        while got < wanted && attempts < PAIRED_ATTEMPTS {
            let token = Token::directed(line, attempts as u64);
            attempts += 1;
            match self.try_directed(line, token)? {
                None => got += 1,
                Some(invalid) => {
                    let fault = self.runner.machine.original.fault;
                    let address = fault.map_or(0, |fault| fault.address);
                    last = Some((invalid, self.runner.cpu.insn_pc & 0xFF_FFFF, address));
                }
            }
        }
        if let Some((invalid, pc, address)) = last.filter(|_| got == 0 && is_shown) {
            println!(
                "directed tool line {number} infeasible: the original is invalid in all {attempts} attempts (last: \
                 {} at pc={pc:06X} address={address:08X}), not compared",
                invalid.name()
            );
        }
        Ok(got > 0)
    }

    /// Runs a value above the cap in full, on the same RAM perturbed and not, until every loop it counts has run
    /// that long. Returns whether the perturbed state was perturbed in full.
    fn run_counted(
        &mut self,
        line: usize,
        number: usize,
        state: &State,
        above: &mut [BTreeSet<usize>],
    ) -> Result<bool, String> {
        let case = std::rc::Rc::clone(&self.runner.case);
        let Some(&constraint) = state.first() else {
            return Ok(true);
        };
        let is_this = |counter: &Counter| u32::from(counter.register) == constraint.at;
        let Some(index) = case.counters.iter().position(is_this) else {
            return Ok(true);
        };
        let loops = &case.counters[index].loops;
        let is_high = constraint.value > u32::from(COUNTER_CAP);
        let mut found = Counted::default();
        while found.attempts < COUNTED_ATTEMPTS
            && !found.is_in_part
            && (found.perturbed.is_none()
                || is_high && !loops.iter().all(|index| found.above.contains(index)))
        {
            self.try_counted(line, loops, &mut found)?;
        }
        above[index].extend(&found.above);

        let register = constraint.at;
        let name = format!(
            "counter line {number} (d{register}.w=0x{:04X}",
            constraint.value
        );
        if let Some(attempt) = found.perturbed {
            println!(
                "{name}): compared unperturbed and perturbed at every sync point on the same fill (attempt \
                 {attempt}); loops of d{register} above 0x{COUNTER_CAP:X} in both passes so far: {}",
                if above[index].is_empty() {
                    "none".to_string()
                } else {
                    self.heads(&above[index])
                }
            );
            return Ok(true);
        }
        if found.is_in_part {
            println!(
                "{name}): the perturbed variant was cut short ({}), so its later reads were never checked against \
                 stale values",
                self.runner.why_in_part()
            );
            return Ok(false);
        }
        let (what, reason) = if found.plain > 0 {
            (
                "no fill valid unperturbed was also valid perturbed",
                "counter_line_unperturbed",
            )
        } else {
            ("no valid state", "caller_counter_uncovered")
        };
        println!(
            "{name}, a value a caller loads): {what} in {} attempts (last: {} at pc={:06X})",
            found.attempts,
            found.last_invalid.map_or("none", Invalid::name),
            self.runner.cpu.insn_pc & 0xFF_FFFF
        );
        Err(reason.to_string())
    }

    fn try_counted(
        &mut self,
        line: usize,
        loops: &[usize],
        found: &mut Counted,
    ) -> Result<(), String> {
        let attempt = found.attempts;
        found.attempts += 1;
        let mut above_plain = BTreeSet::new();
        for is_perturbed in [false, true] {
            let token = Token::Directed {
                line,
                attempt,
                is_perturbed,
            };
            if let Some(invalid) = self.try_directed(line, token)? {
                found.last_invalid = Some(invalid);
                break;
            }
            let repeats = &self.runner.machine.original.repeats;
            let is_above = |index: &usize| repeats[*index] > u32::from(COUNTER_CAP);
            let above: BTreeSet<usize> = loops.iter().copied().filter(is_above).collect();
            if !is_perturbed {
                found.plain += 1;
                above_plain = above;
            } else if self.runner.is_perturbed_in_part(token) {
                found.is_in_part = true;
            } else {
                found.perturbed.get_or_insert(attempt + 1);
                found.above.extend(above_plain.intersection(&above));
            }
        }
        Ok(())
    }

    fn heads(&self, loops: &BTreeSet<usize>) -> String {
        let heads = loops
            .iter()
            .map(|&index| format!("{:06X}", self.runner.case.loops[index].head));
        heads.collect::<Vec<_>>().join(",")
    }

    fn check_line(&self, number: usize, line: &Line) -> Result<(), String> {
        println!(
            "writer line {number}: perturbed replicas compared in full={}, cut short={}",
            line.in_full, line.in_part
        );
        let missing: BTreeSet<usize> = line
            .loops
            .difference(&line.loops_in_full)
            .copied()
            .collect();
        if !missing.is_empty() {
            println!(
                "writer line {number}: no replica perturbed in full ran through the counted loop(s) {} that its \
                 other replicas reach",
                self.heads(&missing)
            );
        } else if line.in_full == 0 {
            println!("writer line {number}: no perturbed variant was compared in full");
        } else {
            return Ok(());
        }
        let reason = if line.in_part > 0 {
            "writer_line_perturb_budget"
        } else {
            "writer_line_unperturbed"
        };
        Err(reason.to_string())
    }

    fn check_counter(&self, counter: &Counter, above: &BTreeSet<usize>) -> Result<(), String> {
        let loops = counter.loops.iter().copied();
        let missing: BTreeSet<usize> = loops.filter(|index| !above.contains(index)).collect();
        if counter.highest <= COUNTER_CAP || missing.is_empty() {
            return Ok(());
        }
        println!(
            "counter d{}: a caller loads it above 0x{COUNTER_CAP:X}, but no caller value line ran the dbf loop(s) {} \
             above 0x{COUNTER_CAP:X} in total in one run, unperturbed and perturbed in full",
            counter.register,
            self.heads(&missing)
        );
        Err("caller_counter_loop_uncovered".to_string())
    }
}
