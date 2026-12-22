//! The rules for a rewrite's text that need to know the original: its registers, sync points and numbers.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result};
use regex::Regex;

use super::c_text::{Call, Constant, Kind, Token, calls, lone_number, number, spaced, tokens};
use super::folding::{Folded, folded};
use super::rust_text::RustText;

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

/// Defines whose value lies in the RAM range but is data.
const DATA_DEFINES: [(i64, &str, u32); 3] = [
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
    /// The text of names.h.
    pub names: &'a str,
}

pub struct Text {
    pub problems: Vec<String>,
    /// The numbers the rewrite mentions, for the harness to try as inputs.
    pub numbers: BTreeSet<u32>,
}

/// A rewrite as C, whatever it is written in.
struct Rewrite<'t, 'a> {
    source: &'t [Token<'a>],
    expanded: &'t [Token<'a>],
    constants: Vec<Constant<'a>>,
    /// How the function begins, as a regular expression.
    head: String,
}

impl Rules<'_> {
    /// Judges a rewrite in C by its `source`, and by its `expanded` lines after preprocessing.
    pub fn read_c(&self, source: &str, expanded: &str) -> Result<Text> {
        let source = tokens(source)?;
        let expanded = without_jumps(expanded)?;
        self.judge(&Rewrite {
            source: &source,
            expanded: &tokens(&expanded).context("after preprocessing")?,
            constants: definitions(&source),
            head: format!(r"\bhand_{:06X}", self.entry),
        })
    }

    pub fn read_rust(&self, source: &str) -> Result<Text> {
        let text = RustText::read(source, self.names)?;
        self.judge(&Rewrite {
            source: &text.source,
            expanded: &text.expanded,
            constants: text.constants,
            head: r"\bpub fn \w+".to_string(),
        })
    }

    fn judge(&self, rewrite: &Rewrite) -> Result<Text> {
        let Rewrite {
            source, expanded, ..
        } = *rewrite;
        let folded = folded(expanded);
        let original = Numbers::of(&tokens(self.translated)?, self.entry);

        let mut problems = self.registers(source)?;
        problems.extend(self.sync_points(source, &rewrite.head)?);
        problems.extend(self.defines(&rewrite.constants)?);
        problems.extend(self.flags(source));
        problems.extend(original.unexplained(source, expanded, &folded));

        let charged = within(&calls(expanded, is_charge));
        let written = expanded.iter().enumerate();
        let written =
            written.filter(|(at, token)| token.kind == Kind::Number && !charged.contains(at));
        let mut numbers: BTreeSet<u32> = written
            .filter_map(|(_, token)| number(token.text))
            .collect();
        let computed = folded
            .iter()
            .filter(|constant| !charged.contains(&constant.start) && !original.is_cost(constant));
        numbers.extend(computed.map(|constant| constant.value));
        Ok(Text { problems, numbers })
    }

    fn registers(&self, source: &[Token]) -> Result<Vec<String>> {
        let used = Regex::new(r"(?:->|\.) ([da]) \[ (\w+) \]")?;
        let used: BTreeSet<String> = used
            .captures_iter(&spaced(source))
            .map(|found| format!("{}{}", &found[1], &found[2]))
            .collect();
        let unknown = used.difference(self.registers);
        Ok(unknown
            .map(|register| format!("uses {register}, which the original never reads or writes"))
            .collect())
    }

    fn sync_points(&self, tokens: &[Token], head: &str) -> Result<Vec<String>> {
        let code = spaced(&without_directives(tokens));
        let mut problems = Vec::new();
        let mut found = BTreeSet::new();
        let point = Regex::new(r"\bSYNC\b(?: \( 0x([0-9A-Fa-f]+) \))?")?;
        for point in point.captures_iter(&code) {
            match point.get(1) {
                Some(address) => {
                    found.insert(i64::from_str_radix(address.as_str(), 16)?);
                }
                None => problems.push("a SYNC without a hexadecimal address".to_string()),
            }
        }
        let declared: BTreeSet<i64> = self.sync.iter().copied().chain([self.entry]).collect();
        if declared.len() <= self.sync.len() {
            problems.push("the sync list has an address twice, or the entry".to_string());
        }
        for point in found.symmetric_difference(&declared) {
            problems.push(if found.contains(point) {
                format!("SYNC(0x{point:06X}) is not in the function's sync list")
            } else {
                format!("the sync list has 0x{point:06X}, but there is no SYNC for it")
            });
        }
        let entry = self.entry;
        let start = format!(r"{head} \([^{{]*\{{ SYNC \( 0x0*(?i:{entry:X}) \) ;");
        if !Regex::new(&start)?.is_match(&code) {
            problems.push(format!("the first statement is not SYNC(0x{entry:06X});"));
        }
        Ok(problems)
    }

    fn defines(&self, constants: &[Constant]) -> Result<Vec<String>> {
        let named = Regex::new(r"(?m)^(?:#define|static inline \w+)\s+(\w+)")?;
        let named: BTreeSet<&str> = named
            .captures_iter(self.names)
            .filter_map(|found| Some(found.get(1)?.as_str()))
            .collect();
        let mut problems = Vec::new();
        for Constant { name, line, value } in constants {
            if named.contains(name.to_lowercase().as_str()) {
                problems.push(format!(
                    "line {line}: names.h already has {}",
                    name.to_lowercase()
                ));
                continue;
            }
            let address = lone_number(value).filter(|value| {
                let in_ram = matches!(value, 0x00E0_0000..=0x00FF_FFFF | 0xFFE0_0000..);
                in_ram && !ADDRESS_MASKS.contains(value)
            });
            if address.is_some_and(|value| !DATA_DEFINES.contains(&(self.entry, *name, value))) {
                problems.push(format!(
                    "line {line}: {name} is a RAM address: use its name in names.h, or add one to db/names"
                ));
            }
        }
        Ok(problems)
    }

    fn flags(&self, tokens: &[Token]) -> Option<String> {
        let code = without_directives(tokens);
        let count =
            |is_wanted: fn(&str) -> bool| code.iter().filter(|token| is_wanted(token.text)).count();
        let sets = count(|text| text.starts_with("m68k_flags_"));
        let seen = count(|text| matches!(text, "m68k_rts" | "m68k_jump_to" | "SYNC"));
        (self.instructions > 2 && sets > 2 * seen).then(|| {
            format!(
                "{sets} m68k_flags_ calls for {seen} exits and SYNCs: set the flags once for each"
            )
        })
    }
}

/// The macros that C defines.
fn definitions<'a>(tokens: &[Token<'a>]) -> Vec<Constant<'a>> {
    let lines = tokens.chunk_by(|left, right| left.line == right.line);
    let defined = lines.filter_map(|line| match line {
        [hash, define, name, value @ ..] if hash.text == "#" && define.text == "define" => {
            Some(Constant {
                name: name.text,
                line: name.line,
                value: value.to_vec(),
            })
        }
        _ => None,
    });
    defined.collect()
}

fn without_directives<'a>(tokens: &[Token<'a>]) -> Vec<Token<'a>> {
    let lines = tokens.chunk_by(|left, right| left.line == right.line);
    lines
        .filter(|line| line[0].text != "#")
        .flatten()
        .copied()
        .collect()
}

/// Leaves only the target of each m68k_jump_to, and not even that when it is one number.
fn without_jumps(expanded: &str) -> Result<String> {
    let jump = Regex::new(
        r"(?xs)do\s*\{\s*\(c\)->pc\ =\ \((?:\w+|(?<target>.*?))\)\ &\ 0xFFFFFFu;
          \s*\(c\)->jump_from\ =\ \(.*?\);\s*\(c\)->jump_kind\ =\ '.';
          \s*__attribute__\(\(musttail\)\)\s*return\ m68k_jump\(\(c\)\);\s*\}\s*while\ \(0\);",
    )?;
    Ok(jump.replace_all(expanded, " $target ").into_owned())
}

fn is_charge(name: &str) -> bool {
    matches!(name, "CHARGE" | "m68k_charge" | "m68k_refresh_skip")
}

fn is_clock_count(name: &str) -> bool {
    let counts = [
        "INSN",
        "SYNC",
        "m68k_sync_point",
        "m68k_muls_extra_cycles",
        "m68k_divu_cycles",
        "m68k_divs_cycles",
    ];
    is_charge(name) || counts.contains(&name)
}

/// The tokens that are part of an argument.
fn within(calls: &[Call]) -> BTreeSet<usize> {
    calls
        .iter()
        .flat_map(|call| call.arguments.iter().cloned().flatten())
        .collect()
}

/// The numbers a rewrite may use without being asked where they come from.
struct Numbers {
    /// What the original's instructions cost.
    costs: BTreeSet<u32>,
    explained: BTreeSet<u32>,
}

impl Numbers {
    fn of(translated: &[Token], entry: i64) -> Numbers {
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
        let mut explained = explained(&written);
        explained.extend(&costs);
        Numbers { costs, explained }
    }

    fn unexplained(&self, source: &[Token], expanded: &[Token], folded: &[Folded]) -> Vec<String> {
        let mut problems = Vec::new();
        let exempt = sites_and_costs(source);
        let mut written = BTreeSet::new();
        for (at, token) in source.iter().enumerate() {
            let Some(value) = number(token.text) else {
                continue;
            };
            if self.explained.contains(&value) {
                written.insert(value);
            } else if !exempt.contains(&at) {
                let Token { line, text, .. } = token;
                problems.push(format!(
                    "line {line}: the original does not use the number {text}"
                ));
            }
        }
        let clocks = calls(expanded, |name| {
            is_charge(name) || matches!(name, "SYNC" | "m68k_sync_point")
        });
        let clocks = within(&clocks);
        for constant in folded {
            let is_explained = [Some(constant.value), constant.before_cast]
                .iter()
                .flatten()
                .any(|value| self.explained.contains(value));
            let is_fine = is_explained
                || clocks.contains(&constant.start)
                || self.is_cost(constant)
                || is_masked_negative(constant, &written);
            if !is_fine {
                problems.push(format!(
                    "line {}: the original does not use the number 0x{:X}, which this computes",
                    constant.tokens[0].line, constant.value
                ));
            }
        }
        problems
    }

    /// Whether it is a sum of instruction costs, added to a count of clocks.
    fn is_cost(&self, constant: &Folded) -> bool {
        let mut tokens = constant.tokens.iter();
        constant.counts_clocks
            && tokens.all(|token| match token.kind {
                Kind::Number => number(token.text).is_some_and(|cost| self.costs.contains(&cost)),
                Kind::Word | Kind::Literal | Kind::Mark => matches!(token.text, "+" | "(" | ")"),
            })
    }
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
    let mut exempt = within(&calls(source, |name| matches!(name, "SYNC" | "CHARGE")));
    for call in calls(source, |name| {
        matches!(name, "m68k_jump_to" | "m68k_divide_by_zero")
    }) {
        let place = call.arguments.get(1).cloned().unwrap_or_default();
        if lone_number(&source[place.clone()]).is_some() {
            exempt.extend(place);
        }
        exempt.extend(call.arguments.get(2).cloned().into_iter().flatten());
    }
    exempt
}

/// Whether it is `-n & 0xFF` or `-n & 0xFFFF`, for an explained number n.
fn is_masked_negative(constant: &Folded, explained: &BTreeSet<u32>) -> bool {
    let has = |mark: &str| constant.tokens.iter().any(|token| token.text == mark);
    let mut masks = constant
        .tokens
        .iter()
        .filter_map(|token| number(token.text))
        .filter(|mask| matches!(mask, 0xFF | 0xFFFF));
    let is_negative = |mask: u32| {
        explained
            .iter()
            .any(|number| number.wrapping_neg() & mask == constant.value)
    };
    has("&") && has("-") && masks.any(is_negative)
}

/// The lines that come from `path` in what the preprocessor printed, each on the line it has there.
pub fn lines_from(expanded: &str, path: &str) -> Result<String> {
    let marker = Regex::new(r#"^#\s*(?:line\s+)?(\d+)\s+"([^"]*)""#)?;
    let mut lines: BTreeMap<usize, String> = BTreeMap::new();
    let mut is_wanted = false;
    let mut line = 0;
    for text in expanded.lines() {
        if let Some(found) = marker.captures(text) {
            line = found[1].parse()?;
            is_wanted = &found[2] == path;
            continue;
        }
        if is_wanted && !text.trim_start().starts_with('#') {
            let joined = lines.entry(line).or_default();
            joined.push(' ');
            joined.push_str(text);
        }
        line += 1;
    }
    let last = lines.keys().last().copied().unwrap_or(0);
    let texts = (1..=last).map(|line| lines.remove(&line).unwrap_or_default());
    Ok(texts.collect::<Vec<_>>().join("\n"))
}
