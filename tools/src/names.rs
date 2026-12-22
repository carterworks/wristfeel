//! Prints build/gen/names.rs: the names in db/names.

use std::collections::{BTreeMap, HashMap};
use std::fs;

use anyhow::{Context, Result, ensure};
use regex::Regex;

struct Row {
    place: String,
    fields: Vec<String>,
}

struct Extent {
    group: String,
    start: u32,
    size: u32,
    place: String,
}

/// "N", "COUNT*N" or "-".
#[derive(Clone, Copy, Default)]
struct Size {
    bytes: Option<u32>,
    count: Option<u32>,
}

impl Size {
    /// Of a value that one instruction moves.
    fn bits(self) -> Option<u32> {
        let is_scalar = matches!(self.bytes, Some(1 | 2 | 4));
        self.bytes.filter(|_| is_scalar).map(|bytes| 8 * bytes)
    }
}

fn constant(name: &str, value: &str) -> String {
    format!("pub const {}: u32 = {value};", name.to_uppercase())
}

fn parse_size(text: &str) -> Result<Size> {
    if text == "-" {
        return Ok(Size::default());
    }
    Ok(match text.split_once('*') {
        Some((count, element)) => {
            let count: u32 = count.parse()?;
            Size {
                bytes: Some(count * element.parse::<u32>()?),
                count: Some(count),
            }
        }
        None => Size {
            bytes: Some(text.parse()?),
            count: None,
        },
    })
}

fn parse_offset(text: &str) -> Result<u32> {
    Ok(match text.strip_prefix("0x") {
        Some(digits) => u32::from_str_radix(digits, 16)?,
        None => text.parse()?,
    })
}

struct Names {
    constants: Vec<String>,
    /// Of each structure.
    fields: BTreeMap<String, Vec<String>>,
    errors: Vec<String>,
    owners: HashMap<String, String>,
    evidence: Regex,
    name: Regex,
}

impl Names {
    fn rows(&mut self, file: &str, columns: usize) -> Result<Vec<Row>> {
        let text =
            fs::read_to_string(format!("db/names/{file}")).with_context(|| file.to_string())?;
        let mut rows = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let place = format!("db/names/{file}:{}", index + 1);
            let mut fields: Vec<String> = line.split_whitespace().map(str::to_string).collect();
            if fields.len() == 2 && fields[0] == "struct" {
                rows.push(Row { place, fields });
            } else if fields.len() < columns {
                self.errors
                    .push(format!("{place}: expected {columns} fields"));
            } else if !self.evidence.is_match(&fields[columns - 1..].join(" ")) {
                self.errors
                    .push(format!("{place}: the evidence names no 6-digit address"));
            } else {
                fields.truncate(columns - 1);
                rows.push(Row { place, fields });
            }
        }
        Ok(rows)
    }

    fn check_name(&mut self, place: &str, name: &str) {
        // The end `_size` is for the constants made here.
        if name.ends_with("_size") || !self.name.is_match(name) {
            self.errors.push(format!("{place}: bad name '{name}'"));
        }
    }

    fn claim(&mut self, place: &str, identifier: &str) {
        let owner = self
            .owners
            .entry(identifier.to_string())
            .or_insert_with(|| place.to_string());
        if owner != place {
            self.errors.push(format!(
                "{place}: '{identifier}' is already defined by {owner}"
            ));
        }
    }

    fn number(&mut self, place: &str, name: &str, value: &str) {
        self.claim(place, name);
        self.constants.push(constant(name, value));
    }

    fn check_overlaps(&mut self, mut extents: Vec<Extent>) {
        extents.sort_by(|a, b| {
            (&a.group, a.start, a.size, &a.place).cmp(&(&b.group, b.start, b.size, &b.place))
        });
        for pair in extents.windows(2) {
            if pair[0].group == pair[1].group && pair[1].start < pair[0].start + pair[0].size {
                self.errors
                    .push(format!("{}: overlaps the entry before it", pair[1].place));
            }
        }
    }

    fn variables(&mut self) -> Result<()> {
        let mut rows = self.rows("ram.txt", 4)?;
        for row in &mut rows {
            row.fields.insert(0, String::new());
        }
        rows.extend(self.rows("overlays.txt", 5)?);
        let mut extents = Vec::new();
        for Row { place, fields } in rows {
            let [group, address, size, name] = &fields[..] else {
                continue;
            };
            self.check_name(&place, name);
            let size = parse_size(size)?;
            let bytes = size.bytes.with_context(|| format!("{place}: no size"))?;
            self.claim(&place, name);
            self.constants.push(match size.bits() {
                Some(bits) => format!(
                    "pub const {}: Variable<u{bits}> = Variable::at(0x{address});",
                    name.to_uppercase()
                ),
                None => constant(name, &format!("0x{address}")),
            });
            self.number(&place, &format!("{name}_size"), &bytes.to_string());
            extents.push(Extent {
                group: group.clone(),
                start: u32::from_str_radix(address, 16)?,
                size: bytes,
                place,
            });
        }
        self.check_overlaps(extents);
        Ok(())
    }

    fn functions(&mut self) -> Result<()> {
        for Row { place, fields } in self.rows("functions.txt", 3)? {
            let [address, name] = &fields[..] else {
                continue;
            };
            self.check_name(&place, name);
            self.number(&place, name, &format!("0x{address}"));
        }
        Ok(())
    }

    fn structures(&mut self) -> Result<()> {
        let mut ends: Vec<(String, u32)> = Vec::new();
        let mut extents = Vec::new();
        for Row { place, fields } in self.rows("structs.txt", 6)? {
            let [_, structure, offset, size, name] = &fields[..] else {
                self.check_name(&place, &fields[1]);
                ends.push((fields[1].clone(), 0));
                continue;
            };
            self.check_name(&place, name);
            let Some((_, end)) = ends.iter_mut().find(|(known, _)| known == structure) else {
                self.errors
                    .push(format!("{place}: unknown struct '{structure}'"));
                continue;
            };
            let (start, size) = (parse_offset(offset)?, parse_size(size)?);
            let bytes = size.bytes.with_context(|| format!("{place}: no size"))?;
            *end = (*end).max(start + bytes);
            self.claim(&place, &format!("{structure}_{name}"));
            let scalar = size.bits().filter(|_| size.count.is_none());
            let line = match scalar {
                Some(bits) => format!(
                    "pub const {}: super::Field<u{bits}> = super::Field::at(0x{start:02X});",
                    name.to_uppercase()
                ),
                None => constant(name, &format!("0x{start:02X}")),
            };
            self.fields.entry(structure.clone()).or_default().push(line);
            extents.push(Extent {
                group: structure.clone(),
                start,
                size: bytes,
                place,
            });
        }
        for (structure, end) in ends {
            let (place, size) = (format!("struct {structure}"), format!("{structure}_size"));
            self.number(&place, &size, &format!("0x{end:X}"));
        }
        self.check_overlaps(extents);
        Ok(())
    }

    fn rom_symbols(&mut self) -> Result<()> {
        for Row { place, fields } in self.rows("rom.txt", 5)? {
            let [address, _, size, name] = &fields[..] else {
                continue;
            };
            self.check_name(&place, name);
            let size = parse_size(size)?;
            self.number(&place, name, &format!("0x{address}"));
            if let Some(bytes) = size.bytes {
                self.number(&place, &format!("{name}_size"), &bytes.to_string());
            }
            if let Some(count) = size.count {
                self.number(&place, &format!("{name}_count"), &count.to_string());
            }
        }
        Ok(())
    }
}

fn read() -> Result<Names> {
    let mut names = Names {
        constants: Vec::new(),
        fields: BTreeMap::new(),
        errors: Vec::new(),
        owners: HashMap::new(),
        evidence: Regex::new(r"\b[0-9A-Fa-f]{6}\b")?,
        name: Regex::new(r"^[a-z][a-z0-9_]*$")?,
    };
    names.variables()?;
    names.functions()?;
    names.structures()?;
    names.rom_symbols()?;
    ensure!(names.errors.is_empty(), "{}", names.errors.join("\n"));
    Ok(names)
}

pub fn print() -> Result<()> {
    let names = read()?;
    println!("use ristar_platform::places::{{Field, Variable}};");
    println!("{}", names.constants.join("\n"));
    for (structure, fields) in &names.fields {
        println!("pub mod {structure} {{\n{}\n}}", fields.join("\n"));
    }
    Ok(())
}
