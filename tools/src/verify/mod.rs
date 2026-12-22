//! Checks hand-written functions against the original.

mod callers;
mod calls;
mod case;
mod chain;
mod checkable;
mod counts;
mod facts;
mod flags;
mod flow;
mod hardware;
mod leaf;
mod listing;
mod machine;
mod states;
mod sync_points;
mod tables;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use anyhow::{Result, ensure};
use ristar_translator::{Database, Insn, Mode, Program, original_program, parse_hex};
use serde_json::json;

use calls::{Code, operands};
use checkable::{Checkable, sync_lists};

struct Original {
    rom: Vec<u8>,
    database: Database,
    program: Program,
}

impl Original {
    fn read() -> Result<Original> {
        let rom = fs::read("rom/ristar.md")?;
        let database = Database::from_repository(Path::new("."))?;
        let program = original_program(&rom, &database)?;
        Ok(Original {
            rom,
            database,
            program,
        })
    }

    /// The function in C, under the name the harness gives the original.
    fn translated(&self, entry: i64) -> Result<String> {
        let function = &self.program.functions()[&entry];
        let mut text = String::new();
        let translated = self.program.function_body(function)?;
        translated
            .body
            .write_named(&format!("orig_{entry:06X}"), &mut text);
        Ok(text)
    }
}

/// Prints what the checks of a rewrite's text need to know about the original.
pub fn print_facts(entry: &str) -> Result<()> {
    let original = Original::read()?;
    let entry = parse_hex(entry)?;
    let code = Code::new(&original.program, &original.database)?;
    let problems = Checkable::new(&code, original.rom.len()).problems(entry);
    if !problems.is_empty() {
        println!("{}", json!({ "problems": problems }));
        return Ok(());
    }
    let insns = code.functions[&entry].insns;
    println!(
        "{}",
        json!({
            "problems": problems,
            "registers": registers(insns.values()),
            "instructions": insns.len(),
            "body": original.translated(entry)?,
        })
    );
    Ok(())
}

/// The registers the instructions name, and the stack pointer.
fn registers<'a>(insns: impl Iterator<Item = &'a Insn>) -> BTreeSet<String> {
    let mut registers = BTreeSet::from(["a7".to_string()]);
    for insn in insns {
        for operand in operands(insn) {
            let is_absolute = matches!(
                operand.mode,
                Mode::Imm | Mode::Absw | Mode::Absl | Mode::Pcdisp | Mode::Pcindex
            );
            if !is_absolute {
                let kind = if operand.mode == Mode::Dreg { 'd' } else { 'a' };
                registers.insert(format!("{kind}{}", operand.reg));
            }
            if matches!(operand.mode, Mode::Index | Mode::Pcindex) {
                let kind = if operand.xareg { 'a' } else { 'd' };
                registers.insert(format!("{kind}{}", operand.xreg));
            }
        }
        let listed = insn.extra.regs.iter().flatten().copied();
        registers.extend(listed.map(listing::register));
    }
    registers
}

/// Writes the files that build a harness for one function; `literals` are the numbers its rewrite mentions.
pub fn write_case(entry: &str, seed: &str, directory: &str, literals: &[&str]) -> Result<()> {
    let original = Original::read()?;
    let entry = parse_hex(entry)?;
    let code = Code::new(&original.program, &original.database)?;
    let literals: Result<BTreeSet<u32>, _> = literals.iter().map(|text| text.parse()).collect();
    let (database, rom) = (&original.database, &original.rom);
    let header = case::header(&code, database, rom, entry, seed.parse()?, &literals?)?;
    let source = case::original_source(&original.translated(entry)?)?;
    fs::write(Path::new(directory).join("case_data.h"), header)?;
    fs::write(Path::new(directory).join("original.c"), source)?;
    Ok(())
}

/// Prints the functions that can be converted now, easiest first.
pub fn print_next(most: usize) -> Result<()> {
    let original = Original::read()?;
    let code = Code::new(&original.program, &original.database)?;
    let checkable = Checkable::new(&code, original.rom.len());
    checkable.print_next(&original.database.replacements, most)
}

/// Prints where a function may let an interrupt in, and how long it runs between those points.
pub fn print_sync_points(entry: &str) -> Result<()> {
    let original = Original::read()?;
    let entry = parse_hex(entry)?;
    let code = Code::new(&original.program, &original.database)?;
    let problems = Checkable::new(&code, original.rom.len()).problems(entry);
    ensure!(problems.is_empty(), "not eligible: {}", problems.join("; "));
    let listed = sync_lists(&original.database.replacements)?.remove(&entry);
    sync_points::print(&code, &original.program, entry, &listed.unwrap_or_default())
}
