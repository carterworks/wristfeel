//! Counts what the original did in the states that were compared, and tells what no state did.

use std::collections::BTreeSet;
use std::rc::Rc;

use super::case::{Case, Count, ExitKind, Source};
use super::runner::Runner;
use super::state::{COUNTER_CAP, Parent, Token};

const MOST_PARENTS: usize = 8;
/// An edge needs states from this many independent ones, unless so few states are asked for.
const LEAST_ROOTS: usize = 4;
/// One state in this many may be perturbed only in part.
const PERTURBED_IN_PART_SHARE: usize = 8;
const MOST_SHOWN: usize = 10;

pub struct Tally {
    insns: Vec<usize>,
    pub edges: Vec<usize>,
    loops: Vec<[usize; 3]>,
}

impl Tally {
    fn new(case: &Case) -> Tally {
        Tally {
            insns: vec![0; case.insns.len()],
            edges: vec![0; case.edges.len()],
            loops: vec![[0; 3]; case.loops.len()],
        }
    }

    fn entered(&self, index: usize) -> usize {
        self.loops[index].iter().sum()
    }
}

/// Which states take an edge.
#[derive(Clone, Default)]
pub struct Ways {
    focused: usize,
    /// Generated states, and lines written by hand, that take it or whose neighbours do.
    generated_roots: BTreeSet<u64>,
    by_hand_roots: BTreeSet<usize>,
    /// States to draw neighbours of: first the generated, then those written by hand.
    pub generated: Vec<Parent>,
    pub by_hand: Vec<Parent>,
}

pub struct Coverage {
    case: Rc<Case>,
    pub generated: Tally,
    directed: Tally,
    pub ways: Vec<Ways>,
    least_states: usize,
    pub least_roots: usize,
    jumps: Vec<usize>,
    zero_divides: Vec<usize>,
    impossible_divides: Vec<usize>,
    perturbed: usize,
    perturbed_in_part: usize,
    /// For each counter: states with it lowered, and paired ones among them that had set it.
    capped: Vec<[usize; 2]>,
}

pub struct Summary {
    pub insns: usize,
    pub edges: usize,
    pub rarest_edge: usize,
}

impl Coverage {
    pub fn new(case: Rc<Case>, least_states: usize) -> Coverage {
        Coverage {
            generated: Tally::new(&case),
            directed: Tally::new(&case),
            ways: vec![Ways::default(); case.edges.len()],
            least_states,
            least_roots: LEAST_ROOTS.min(least_states),
            jumps: vec![0; case.jump_targets.len()],
            zero_divides: vec![0; case.divides.len()],
            impossible_divides: vec![0; case.divides.len()],
            perturbed: 0,
            perturbed_in_part: 0,
            capped: vec![[0; 2]; case.counters.len()],
            case,
        }
    }

    /// Counts a state in which nothing differed.
    pub fn add(&mut self, token: Token, runner: &Runner) {
        let source = token.source(&self.case);
        if token.is_perturbed() && source.is_none_or(|source| source == Source::Paired) {
            self.perturbed += 1;
            if runner.is_perturbed_in_part(token) {
                self.perturbed_in_part += 1;
                if self.perturbed_in_part <= MOST_SHOWN {
                    let why = runner.why_in_part();
                    println!(
                        "perturbed state {}: {why}; compared, counted as cut short",
                        token.number()
                    );
                }
            }
        }
        for (counts, capped) in self.capped.iter_mut().zip(&runner.about.capped) {
            counts[0] += usize::from(capped.is_some());
            counts[1] += usize::from(*capped == Some(true));
        }
        self.add_path(token, runner);
        self.add_exit(token, runner);
    }

    fn add_path(&mut self, token: Token, runner: &Runner) {
        let run = &runner.machine.original;
        let is_directed = matches!(token, Token::Directed { .. });
        let tally = if is_directed {
            &mut self.directed
        } else {
            &mut self.generated
        };
        for (count, reached) in tally.insns.iter_mut().zip(&run.reached) {
            *count += usize::from(*reached);
        }
        for (each, (counts, repeats)) in self
            .case
            .loops
            .iter()
            .zip(tally.loops.iter_mut().zip(&run.repeats))
        {
            if run.reached[self.case.place(each.head)] {
                counts[(*repeats).min(2) as usize] += 1;
            }
        }
        for (index, _) in run.taken.iter().enumerate().filter(|(_, taken)| **taken) {
            tally.edges[index] += 1;
            self.ways[index].add(index, token, &self.case);
        }
    }

    fn add_exit(&mut self, token: Token, runner: &Runner) {
        let exit = runner.machine.original.exit;
        let is_directed = matches!(token, Token::Directed { .. });
        if exit.kind == ExitKind::DivideByZero {
            for (index, divide) in self.case.divides.iter().enumerate() {
                if divide.site == exit.site {
                    self.zero_divides[index] += usize::from(!is_directed);
                    self.impossible_divides[index] += usize::from(divide.never_by_zero);
                }
            }
        } else if exit.kind == ExitKind::Computed && !is_directed {
            for (count, jump) in self.jumps.iter_mut().zip(&self.case.jump_targets) {
                *count += usize::from(*jump == (exit.site, exit.target));
            }
        }
    }

    /// Independent states that take an edge. A person may choose lines that share what makes a wrong rewrite look
    /// right, so those count for at most half.
    fn roots(&self, edge: usize) -> usize {
        let ways = &self.ways[edge];
        ways.generated_roots.len() + ways.by_hand_roots.len().min(self.least_roots / 2)
    }

    pub fn has_enough_states(&self, edge: usize) -> bool {
        self.generated.edges[edge] >= self.least_states
    }

    pub fn has_enough_roots(&self, edge: usize) -> bool {
        self.roots(edge) >= self.least_roots
    }

    /// Whether neighbours of another line written by hand would help the edge.
    pub fn wants_line(&self, edge: usize) -> bool {
        let ways = &self.ways[edge];
        let lines = ways.by_hand_roots.len();
        !self.has_enough_roots(edge) && lines < self.least_roots / 2 && lines < ways.by_hand.len()
    }

    /// Says what was covered, and returns the reason when that is not enough.
    pub fn report(&self) -> Result<Summary, String> {
        let mut problems = Problems::default();
        let insns = self.report_insns(&mut problems);
        let edges = self.report_edges(&mut problems);
        for (count, (site, target)) in self.jumps.iter().zip(&self.case.jump_targets) {
            if *count == 0 {
                problems.missing(&format!("jump target {site:06X} -> {target:06X}"));
            }
        }
        for index in 0..self.case.loops.len() {
            self.report_loop(index, &mut problems);
        }
        self.report_divides(&mut problems);
        let summary = Summary {
            insns,
            edges,
            rarest_edge: self.rarest_edge(),
        };
        if problems.is_proof_wrong {
            println!(
                "a state (generated, focused or directed) reached an edge, instruction, loop count or zero divisor \
                 the tool proved impossible: the proof is wrong"
            );
        }
        println!(
            "coverage insns={}/{} edges={}/{} min_edge_states={} min_edge_roots={} rarest_edge_states={} \
             (generated states only)",
            summary.insns,
            self.case.insns.len(),
            summary.edges,
            self.case.edges.len(),
            self.least_states,
            self.least_roots,
            summary.rarest_edge
        );
        if problems.is_proof_wrong {
            Err("proof_contradicted".to_string())
        } else if problems.is_missing {
            Err("coverage".to_string())
        } else {
            Ok(summary)
        }
    }

    fn rarest_edge(&self) -> usize {
        let edges = self.case.edges.iter().zip(&self.generated.edges);
        let counts = edges
            .filter(|(edge, _)| !edge.is_dead)
            .map(|(_, count)| *count);
        counts.min().unwrap_or(0)
    }

    /// Returns how many instructions need no more states.
    fn report_insns(&self, problems: &mut Problems) -> usize {
        let mut covered = 0;
        for (index, insn) in self.case.insns.iter().enumerate() {
            let (generated, directed) = (self.generated.insns[index], self.directed.insns[index]);
            let address = insn.address;
            if insn.is_dead {
                let reached = generated + directed;
                println!(
                    "instruction {address:06X} unreachable (proven), states reaching it={reached}"
                );
                problems.is_proof_wrong |= reached > 0;
            } else if generated == 0 {
                problems.missing(&format!(
                    "instruction {address:06X} (generated states: 0, directed: {directed})"
                ));
                continue;
            }
            covered += 1;
        }
        covered
    }

    /// Returns how many edges need no more states.
    fn report_edges(&self, problems: &mut Problems) -> usize {
        let mut covered = 0;
        for (index, edge) in self.case.edges.iter().enumerate() {
            let ways = &self.ways[index];
            let name = format!("edge {:06X} -> {:06X}", edge.from, edge.to);
            let (generated, directed) = (self.generated.edges[index], self.directed.edges[index]);
            let (drawn, by_hand) = (ways.generated_roots.len(), ways.by_hand_roots.len());
            println!(
                "{name} generated={generated} (focused={}) directed={directed} roots={drawn}+{by_hand}",
                ways.focused
            );
            if edge.is_dead {
                println!("{name} infeasible (proven), not required");
                problems.is_proof_wrong |= generated + directed > 0;
            } else if !(self.has_enough_states(index) && self.has_enough_roots(index)) {
                problems.missing(&format!(
                    "{name}: {generated} generated states from {} independent roots ({drawn} generated, {by_hand} \
                     writer lines, at most {} of them counted), minimum {} states from {} roots",
                    self.roots(index),
                    self.least_roots / 2,
                    self.least_states,
                    self.least_roots
                ));
                continue;
            }
            covered += 1;
        }
        covered
    }

    fn report_loop(&self, index: usize, problems: &mut Problems) {
        let each = &self.case.loops[index];
        let [zero, one, many] = self.generated.loops[index];
        print!(
            "loop {:06X} back {:06X} generated entered={} zero={zero} one={one} many={many} directed entered={}",
            each.head,
            each.back,
            self.generated.entered(index),
            self.directed.entered(index)
        );
        let counts = [
            (Count::Zero, "zero"),
            (Count::One, "one"),
            (Count::Many, "many"),
        ];
        for (_, name) in counts
            .iter()
            .filter(|(count, _)| each.impossible.contains(count))
        {
            print!(" {name}=impossible(proven)");
        }
        println!();
        let name = format!("loop {:06X}", each.head);
        let is_reached = |count: Count| {
            self.generated.loops[index][count as usize] + self.directed.loops[index][count as usize]
                > 0
        };
        if each.impossible.iter().copied().any(is_reached) {
            println!("{name}: a state reached a count the tool proved impossible");
            problems.is_proof_wrong = true;
        }
        let mut edges = self.case.edges.iter();
        let is_never_repeated =
            edges.any(|edge| edge.is_dead && (edge.from, edge.to) == (each.back, each.head));
        if self.case.insns[self.case.place(each.head)].is_dead || is_never_repeated {
            println!("{name} unreachable or never repeated (proven), not required");
            return;
        }
        if self.generated.entered(index) == 0 {
            problems.missing(&format!("{name}: never entered"));
        }
        for (count, word) in counts {
            if !each.impossible.contains(&count) && self.generated.loops[index][count as usize] == 0
            {
                problems.missing(&format!("{name}: no {word}-iteration state"));
            }
        }
    }

    fn report_divides(&self, problems: &mut Problems) {
        for (index, divide) in self.case.divides.iter().enumerate() {
            let (site, zero) = (divide.site, self.zero_divides[index]);
            let proven = if divide.never_by_zero {
                " (divisor proven nonzero)"
            } else {
                ""
            };
            println!("divide {site:06X} zero_divisor_states={zero}{proven}");
            let impossible = self.impossible_divides[index];
            if impossible > 0 {
                println!(
                    "divide {site:06X}: {impossible} state(s) divided by zero where the tool proved the divisor \
                     nonzero"
                );
                problems.is_proof_wrong = true;
            }
            if !divide.never_by_zero && zero == 0 {
                problems.missing(&format!(
                    "divide {site:06X}: no generated state divides by zero there, and the tool cannot prove the \
                     divisor nonzero"
                ));
            }
        }
    }

    /// Returns the reason when too many states were perturbed only in part.
    pub fn report_perturbed(&self) -> Result<(), String> {
        println!(
            "perturbed compared ordinary states={}, cut short by the perturbation budget or read set={} (at most 1 \
             in {PERTURBED_IN_PART_SHARE})",
            self.perturbed, self.perturbed_in_part
        );
        if self.perturbed_in_part * PERTURBED_IN_PART_SHARE > self.perturbed {
            return Err("perturb_truncated".to_string());
        }
        Ok(())
    }

    pub fn report_counters(&self) {
        for (counter, [capped, set]) in self.case.counters.iter().zip(&self.capped) {
            println!(
                "counter d{}: the cap rewrote its low word to below 0x{:X} in {capped} compared states ({set} of \
                 them tool directed lines that drew it above 0x{COUNTER_CAP:X}); {} caller value(s) ran uncapped",
                counter.register,
                COUNTER_CAP + 1,
                counter.values
            );
        }
    }
}

#[derive(Default)]
struct Problems {
    is_missing: bool,
    is_proof_wrong: bool,
}

impl Problems {
    fn missing(&mut self, what: &str) {
        println!("uncovered {what}");
        self.is_missing = true;
    }
}

impl Ways {
    fn add(&mut self, edge: usize, token: Token, case: &Case) {
        match token {
            Token::Generated(number) => {
                self.add_root(number);
                if self.generated.len() < MOST_PARENTS {
                    self.generated.push(Parent::Generated(number));
                }
            }
            Token::Focused { parent, .. } => {
                self.focused += 1;
                match parent {
                    Parent::Generated(number) => self.add_root(number),
                    Parent::ByHand { line, .. } if self.by_hand_roots.len() < LEAST_ROOTS => {
                        self.by_hand_roots.insert(case.by_hand.line(line));
                    }
                    Parent::ByHand { .. } => {}
                }
            }
            Token::Directed { line, attempt, .. } => {
                let is_by_hand = token.source(case) == Some(Source::ByHand);
                // The repeats of a line are one sample, chosen by whoever wrote it.
                let is_same = |parent: &Parent| match *parent {
                    Parent::ByHand { line: other, .. } => {
                        case.by_hand.line(other) == case.by_hand.line(line)
                    }
                    Parent::Generated(_) => false,
                };
                if is_by_hand
                    && self.by_hand.len() < MOST_PARENTS
                    && !self.by_hand.iter().any(is_same)
                {
                    let slot = edge * MOST_PARENTS + self.by_hand.len();
                    self.by_hand.push(Parent::ByHand {
                        slot,
                        line,
                        attempt,
                    });
                }
            }
        }
    }

    fn add_root(&mut self, number: u64) {
        if self.generated_roots.len() < LEAST_ROOTS {
            self.generated_roots.insert(number);
        }
    }
}
