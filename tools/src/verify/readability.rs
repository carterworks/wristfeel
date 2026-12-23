//! The rules for a rewrite's text that need to know the original: its registers, sync points and numbers.

use std::collections::BTreeSet;

use anyhow::Result;
use regex::Regex;

use super::folding::{Folded, folded};
use super::text::{
    Call, Constant, Kind, Names, Rewrite, Token, calls, lone_number, number, spaced, steps, tokens,
};

const PLAIN_NUMBERS: [u32; 25] = [
    0,
    1,
    2,
    3,
    4,
    7,
    8,
    15,
    16,
    24,
    31,
    32,
    0x7F,
    0x80,
    0xFF,
    0x7FFF,
    0x8000,
    0xFFFF,
    0xFF00,
    0xFF_FFFF,
    0xFFFF_0000,
    0xFFFF_FF00,
    0x7FFF_FFFF,
    0x8000_0000,
    0xFFFF_FFFF,
];
const ADDRESS_MASKS: [u32; 3] = [0xFFFF_FFFF, 0xFFFF_0000, 0xFFFF_FF00];

/// Constants whose value lies in the RAM range but is data.
const DATA_CONSTANTS: [(i64, &str, u32); 3] = [
    // Two palette words, 0x00EE and 0xEEEE, that fill palette RAM.
    (0x01_2956, "WHITE_COLOUR_PAIR", 0x00EE_EEEE),
    // The bank that `ori.l` at 015326 adds to a word from a table: no single address.
    (0x01_4F2A, "WORK_RAM_BANK", 0x00FF_0000),
    // The 16.16 number 0xE0.0, which 01352E stores into FFE580.
    (0x01_34AE, "ENTRY_SHARED_VALUE", 0x00E0_0000),
];

pub struct Rules<'a> {
    pub entry: i64,
    /// The original in C.
    pub translated: &'a str,
    pub instructions: usize,
    pub registers: &'a BTreeSet<String>,
    pub sync: &'a [i64],
    pub names: &'a Names<'a>,
}

pub struct Text {
    pub problems: Vec<String>,
    /// The numbers the rewrite mentions, for the harness to try as inputs.
    pub numbers: BTreeSet<u32>,
}

impl Rules<'_> {
    pub fn judge(&self, rewrite: &str) -> Result<Text> {
        let rewrite = Rewrite::read(rewrite, self.names)?;
        let (source, expanded) = (&rewrite.source, &rewrite.expanded);
        let folded = folded(expanded);
        let known = known(&tokens(self.translated)?, self.entry);

        let mut problems = self.registers(source)?;
        problems.extend(self.sync_points(source)?);
        problems.extend(self.constants(&rewrite.constants));
        problems.extend(self.flags(source));
        problems.extend(unexplained(&known, source, expanded, &folded));

        let charged = within(&steps(expanded, is_charge));
        let written = expanded.iter().enumerate();
        let written =
            written.filter(|(at, token)| token.kind == Kind::Number && !charged.contains(at));
        let mut numbers: BTreeSet<u32> = written
            .filter_map(|(_, token)| number(token.text))
            .collect();
        let computed = folded
            .iter()
            .filter(|constant| !charged.contains(&constant.start));
        numbers.extend(computed.map(|constant| constant.value));
        Ok(Text { problems, numbers })
    }

    fn registers(&self, source: &[Token]) -> Result<Vec<String>> {
        let used = Regex::new(r"\. ([da]) \[ (\w+) \]")?;
        let used: BTreeSet<String> = used
            .captures_iter(&spaced(source))
            .map(|found| format!("{}{}", &found[1], &found[2]))
            .collect();
        let unknown = used.difference(self.registers);
        Ok(unknown
            .map(|register| format!("uses {register}, which the original never reads or writes"))
            .collect())
    }

    fn sync_points(&self, tokens: &[Token]) -> Result<Vec<String>> {
        let code = spaced(tokens);
        let mut problems = Vec::new();
        let mut found = BTreeSet::new();
        let point = Regex::new(r"\bcpu \. sync\b(?: \( 0x([0-9A-F]+) \))?")?;
        for point in point.captures_iter(&code) {
            match point.get(1) {
                Some(address) => {
                    found.insert(i64::from_str_radix(address.as_str(), 16)?);
                }
                None => problems.push("a sync without a hexadecimal address".to_string()),
            }
        }
        let declared: BTreeSet<i64> = self.sync.iter().copied().chain([self.entry]).collect();
        if declared.len() <= self.sync.len() {
            problems.push("the sync list has an address twice, or the entry".to_string());
        }
        for point in found.symmetric_difference(&declared) {
            problems.push(if found.contains(point) {
                format!("sync(0x{point:06X}) is not in the function's sync list")
            } else {
                format!("the sync list has 0x{point:06X}, but there is no sync for it")
            });
        }
        let entry = self.entry;
        let start = format!(r"\bpub fn \w+ \([^{{]*\{{ cpu \. sync \( 0x{entry:06X} \) \? ;");
        if !Regex::new(&start)?.is_match(&code) {
            problems.push(format!(
                "the first statement is not cpu.sync(0x{entry:06X})?;"
            ));
        }
        Ok(problems)
    }

    fn constants(&self, constants: &[Constant]) -> Vec<String> {
        let paths = self.names.keys().map(|path| path.replace("::", "_"));
        let named: BTreeSet<String> = paths.map(|path| path.to_uppercase()).collect();
        let mut problems = Vec::new();
        for Constant { name, line, value } in constants {
            if named.contains(*name) {
                problems.push(format!("line {line}: names.rs already has {name}"));
                continue;
            }
            let address = lone_number(value).filter(|value| {
                let in_ram = matches!(value, 0x00E0_0000..=0x00FF_FFFF | 0xFFE0_0000..);
                in_ram && !ADDRESS_MASKS.contains(value)
            });
            if address.is_some_and(|value| !DATA_CONSTANTS.contains(&(self.entry, *name, value))) {
                problems.push(format!(
                    "line {line}: {name} is a RAM address: use its name in names.rs, or add one to db/names"
                ));
            }
        }
        problems
    }

    fn flags(&self, tokens: &[Token]) -> Option<String> {
        let sets = steps(tokens, |name| name.starts_with("flags_")).len();
        let seen = steps(tokens, |name| matches!(name, "rts" | "jump" | "sync")).len();
        (self.instructions > 2 && sets > 2 * seen).then(|| {
            format!("{sets} flags_ calls for {seen} exits and syncs: set the flags once for each")
        })
    }
}

fn is_charge(name: &str) -> bool {
    matches!(name, "charge" | "refresh_skip")
}

/// Whether the original's C counts clocks with this.
fn is_clock_count(name: &str) -> bool {
    let counts = [
        "INSN",
        "m68k_refresh_skip",
        "m68k_mulu_extra_cycles",
        "m68k_muls_extra_cycles",
        "m68k_divu_cycles",
        "m68k_divs_cycles",
    ];
    counts.contains(&name)
}

/// The tokens that are part of an argument.
fn within(calls: &[Call]) -> BTreeSet<usize> {
    calls
        .iter()
        .flat_map(|call| call.arguments.iter().cloned().flatten())
        .collect()
}

/// The numbers a rewrite may use without being asked where they come from.
fn known(translated: &[Token], entry: i64) -> BTreeSet<u32> {
    let clock_counts = calls(translated, is_clock_count);
    let addresses = clock_counts
        .iter()
        .filter(|call| translated[call.name].text == "INSN")
        .filter_map(|call| call.arguments.first().cloned());
    let addresses: BTreeSet<usize> = addresses.flatten().collect();
    let clock_counts = within(&clock_counts);
    let mut costs = BTreeSet::new();
    let mut written = BTreeSet::new();
    for (at, token) in translated.iter().enumerate() {
        let value = number(token.text).filter(|value| i64::from(*value) != entry);
        let Some(value) = value.filter(|_| !addresses.contains(&at)) else {
            continue;
        };
        if clock_counts.contains(&at) {
            costs.insert(value);
        } else {
            written.insert(value);
        }
    }
    let mut known = explained(&written);
    known.extend(&costs);
    known
}

fn unexplained(
    known: &BTreeSet<u32>,
    source: &[Token],
    expanded: &[Token],
    folded: &[Folded],
) -> Vec<String> {
    let mut problems = Vec::new();
    let exempt = sites_and_costs(source);
    for (at, token) in source.iter().enumerate() {
        let Some(value) = number(token.text) else {
            continue;
        };
        if !known.contains(&value) && !exempt.contains(&at) {
            let Token { line, text, .. } = token;
            problems.push(format!(
                "line {line}: the original does not use the number {text}"
            ));
        }
    }
    let clocks = within(&steps(expanded, |name| is_charge(name) || name == "sync"));
    for constant in folded {
        let is_explained = [Some(constant.value), constant.before_cast]
            .iter()
            .flatten()
            .any(|value| known.contains(value));
        let is_fine = is_explained || clocks.contains(&constant.start);
        if !is_fine {
            problems.push(format!(
                "line {}: the original does not use the number 0x{:X}, which this computes",
                constant.tokens[0].line, constant.value
            ));
        }
    }
    problems
}

/// `written`, and what a readable rewrite makes of those numbers: parts, negatives, neighbours, distances and products.
fn explained(written: &BTreeSet<u32>) -> BTreeSet<u32> {
    let mut explained = BTreeSet::from(PLAIN_NUMBERS);
    for &value in written {
        let parts = [
            value,
            value.wrapping_neg(),
            value & 0xFF,
            value & 0xFFFF,
            value & 0xFF_FFFF,
            value as i8 as u32,
            value as i16 as u32,
        ];
        explained.extend(parts);
        explained.extend(parts.map(u32::wrapping_neg));
        for neighbour in [value.wrapping_add(1), value.wrapping_sub(1)] {
            explained.insert(neighbour);
            if value <= 0xFFFF {
                explained.insert(neighbour & 0xFFFF);
            }
            if value <= 0xFF {
                explained.insert(neighbour & 0xFF);
            }
        }
        for &other in written {
            let distance = value.wrapping_sub(other);
            explained.extend([distance, distance & 0xFFFF]);
            if let Some(product) = value
                .checked_mul(other)
                .filter(|product| *product < 0x1_0000)
            {
                explained.extend([product, product.wrapping_neg()]);
            }
        }
    }
    explained
}

/// The arguments that say where the original is or what it costs.
fn sites_and_costs(source: &[Token]) -> BTreeSet<usize> {
    let mut exempt = within(&steps(source, |name| matches!(name, "sync" | "charge")));
    for step in steps(source, |name| matches!(name, "jump" | "divide_by_zero")) {
        let [first, rest @ ..] = &step.arguments[..] else {
            continue;
        };
        if lone_number(&source[first.clone()]).is_some() {
            exempt.extend(first.clone());
        }
        exempt.extend(rest.iter().cloned().flatten());
    }
    exempt
}
