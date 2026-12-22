use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use rayon::prelude::*;

use crate::database::Database;
use crate::functions::{Analysis, analyze};
use crate::m68k_core::{Image, opcode_table};
use crate::ramcode;
use crate::text::{Error, hex06};

use super::metadata::{check_deferred, metadata_json};
use super::program::{FunctionBody, Program, segment_array_name};
use super::replacements::read_replacements;
use super::sync::validate_sync_lists;

const MAX_INSTRUCTIONS_PER_FILE: usize = 2500;

const HEADER: &str = "#include \"gen.h\"\n";

type PcHighs = BTreeMap<i64, i64>;

pub fn infer_pc_highs(analysis: &Analysis) -> PcHighs {
    let image = &analysis.image;
    let mut found: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    for function in analysis.functions.values() {
        let source = image.segment_index_of(function.entry);
        for insn in function.insns.values() {
            let Some(target) = insn.target else {
                continue;
            };
            let Some(index) = image.segment_index_of(target & 0xFF_FFFF) else {
                continue;
            };
            if Some(index) == source || image.segments[index].base == 0 {
                continue;
            }
            found
                .entry(i64::from(image.segments[index].base))
                .or_default()
                .insert((target >> 24) & 0xFF);
        }
    }
    found
        .into_iter()
        .filter_map(|(base, values)| match values.first() {
            Some(&high) if values.len() == 1 => Some((base, high)),
            Some(_) | None => None,
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    entry: i64,
    instructions: usize,
    segments: Vec<usize>,
    body: Option<FunctionBody>,
    wrapper: String,
}

pub fn function_units(program: &mut Program) -> Result<Vec<Unit>, Error> {
    let shared: &Program = program;
    let translated: Vec<_> = shared
        .entries()
        .par_iter()
        .map(|&entry| match shared.functions().get(&entry) {
            None => Ok((None, None)),
            Some(function) => shared
                .function_body(function)
                .map(|body| (Some(shared.segments_of(function)), Some(body))),
        })
        .collect();
    let entries = program.entries().to_vec();
    let mut units = Vec::with_capacity(entries.len());
    for (entry, result) in entries.into_iter().zip(translated) {
        let (segments, translated) = result?;
        let unit = match translated {
            Some(translated) => {
                program.account(&translated.costs);
                Unit {
                    entry,
                    instructions: translated.costs.len(),
                    segments: segments.unwrap_or_default(),
                    body: Some(translated.body),
                    wrapper: program.game_wrapper_code(entry),
                }
            }
            None => {
                let symbol = program
                    .replacements()
                    .get(&entry)
                    .expect("an entry without a body is a replacement");
                Unit {
                    entry,
                    instructions: 0,
                    segments: Vec::new(),
                    body: None,
                    wrapper: program.external_wrapper_code(entry, symbol),
                }
            }
        };
        units.push(unit);
    }
    Ok(units)
}

/// The name and text of a generated file.
type File = (String, String);

pub struct Translation {
    /// In name order, the order they are linked in.
    pub files: Vec<File>,
}

fn segment_arrays(program: &Program, segments: &[usize], out: &mut String) {
    for &index in segments {
        let segment = program.segment(index);
        let _ = writeln!(
            out,
            "static const uint8_t {}[{}u] = {{",
            segment_array_name(segment),
            segment.len()
        );
        for chunk in segment.data.chunks(16) {
            out.push_str("  ");
            for (position, byte) in chunk.iter().enumerate() {
                if position > 0 {
                    out.push(' ');
                }
                let _ = write!(out, "0x{byte:02X},");
            }
            out.push('\n');
        }
        out.push_str("};\n");
    }
}

fn function_file(program: &Program, units: &[Unit]) -> String {
    let mut out =
        String::with_capacity(units.iter().map(|unit| unit.instructions).sum::<usize>() * 200);
    out.push_str(HEADER);
    out.push('\n');
    let mut segments: Vec<usize> = Vec::new();
    for unit in units {
        for &index in &unit.segments {
            if !segments.contains(&index) {
                segments.push(index);
            }
        }
    }
    if !segments.is_empty() {
        segment_arrays(program, &segments, &mut out);
        out.push('\n');
    }
    for unit in units {
        match &unit.body {
            None => out.push_str(&unit.wrapper),
            Some(body) => {
                body.write_named(&program.name_of(unit.entry), &mut out);
                out.push_str(&unit.wrapper);
            }
        }
    }
    out
}

pub fn function_files(program: &Program, units: &[Unit]) -> Vec<File> {
    let mut groups: Vec<&[Unit]> = Vec::new();
    let mut start = 0;
    let mut count = 0;
    for (index, unit) in units.iter().enumerate() {
        if index > start && count + unit.instructions > MAX_INSTRUCTIONS_PER_FILE {
            groups.push(&units[start..index]);
            start = index;
            count = 0;
        }
        count += unit.instructions;
    }
    if start < units.len() {
        groups.push(&units[start..]);
    }
    groups
        .par_iter()
        .enumerate()
        .map(|(index, group)| (format!("gen_{index:03}.c"), function_file(program, group)))
        .collect()
}

pub fn header(program: &Program) -> String {
    let mut lines: Vec<String> = [
        "#ifndef RISTAR_GEN_H",
        "#define RISTAR_GEN_H",
        "",
        "#include <stdint.h>",
        "#include <string.h>",
        "",
        "#include \"m68k.h\"",
        "#include \"bus.h\"",
        "",
        "extern const uint8_t m68k_opcode_cycles[65536];",
        "",
    ]
    .map(String::from)
    .to_vec();
    lines.extend(program.prototypes());
    lines.push(String::new());
    lines.push("#endif".to_string());
    lines.join("\n") + "\n"
}

pub fn functab(program: &Program) -> String {
    let mut out = String::with_capacity(program.entries().len() * 32 + 256);
    out.push_str(HEADER);
    out.push_str("\nconst struct m68k_func m68k_functab[] = {\n");
    for &entry in program.entries() {
        let name = hex06(entry);
        let _ = writeln!(out, "  {{ 0x{name}u, fn_{name} }},");
    }
    out.push_str(
        "};\nconst unsigned m68k_functab_len = sizeof m68k_functab / sizeof m68k_functab[0];\n",
    );
    out
}

pub fn cycles() -> String {
    let table = opcode_table();
    let mut out = String::with_capacity(table.len() * 5 + 128);
    out.push_str("#include <stdint.h>\n\nconst uint8_t m68k_opcode_cycles[65536] = {\n");
    for chunk in table.chunks(16) {
        out.push_str("  ");
        for (position, cycles) in chunk.iter().enumerate() {
            if position > 0 {
                out.push(' ');
            }
            let _ = write!(out, "{cycles},");
        }
        out.push('\n');
    }
    out.push_str("};\n");
    out
}

fn loaded_image(rom: &[u8], database: &Database) -> Result<Image, Error> {
    let mut image = Image::from_rom(rom)?;
    for block in ramcode::read_blocks(&database.ramcode)? {
        image.add_segment(block.destination, &block.decompress(rom)?, &block.name)?;
    }
    Ok(image)
}

/// Translates the program; with `hand`, the functions of `replacements.txt` are left to their
/// hand-written versions.
pub fn translate(rom: &[u8], database: &Database, hand: bool) -> Result<Translation, Error> {
    let image = loaded_image(rom, database)?;
    let replacements = read_replacements(&database.replacements, &image, hand)?;
    let analysis = analyze(image, database, replacements.keys().copied())?;
    let pc_highs = infer_pc_highs(&analysis);
    let symbols = replacements
        .iter()
        .map(|(&addr, item)| (addr, item.symbol.clone()));
    let mut program = Program::new(analysis, symbols, pc_highs);
    let units = function_units(&mut program)?;
    let deferred = validate_sync_lists(&program, &replacements)?;
    let metadata = program.metadata()?;
    check_deferred(&metadata, &deferred)?;
    let mut files = function_files(&program, &units);
    let named = |name: &str, contents: String| (name.to_string(), contents);
    files.extend([
        named("gen.h", header(&program)),
        named("gen_functab.c", functab(&program)),
        named("gen_cycles.c", cycles()),
        named("functions.json", metadata_json(&metadata)),
        named("defer_set.c", defer_set(&deferred)),
    ]);
    files.sort();
    Ok(Translation { files })
}

/// The instructions inside hand-written functions, where the original code must not be
/// interrupted either when the two are compared.
fn defer_set(addresses: &[i64]) -> String {
    let mut out = String::from("#include <stdint.h>\n\nconst uint32_t m68k_defer_set[] = {\n");
    for &address in addresses {
        let _ = writeln!(out, "  0x{}u,", hex06(address));
    }
    if addresses.is_empty() {
        out.push_str("  0,\n");
    }
    let _ = writeln!(
        out,
        "}};\nconst unsigned m68k_defer_len = {}u;",
        addresses.len()
    );
    out
}

/// The program as the ROM holds it, before anything replaces a function.
pub fn original_program(rom: &[u8], database: &Database) -> Result<Program, Error> {
    let analysis = analyze(loaded_image(rom, database)?, database, [])?;
    Ok(Program::new(analysis, [], BTreeMap::new()))
}
