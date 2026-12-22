//! Checks hand-written functions against the original.

mod callers;
mod calls;
mod chain;
mod checkable;
mod counts;
mod facts;
mod flags;
mod hardware;
mod leaf;
mod listing;
mod machine;
mod sync_points;
mod tables;

use std::fs;
use std::path::Path;

use anyhow::{Result, ensure};
use ristar_translator::{Database, Program, original_program, parse_hex};
use serde_json::json;

use calls::Code;
use checkable::{Checkable, sync_lists};
use facts::Facts;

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
}

/// Prints what is known about each of the functions before any state of them is run.
pub fn print_facts(entries: &[&str]) -> Result<()> {
    let original = Original::read()?;
    let code = Code::new(&original.program, &original.database)?;
    let checkable = Checkable::new(&code, original.rom.len());
    for entry in entries {
        let entry = parse_hex(entry)?;
        let problems = checkable.problems(entry);
        let mut facts = match &problems[..] {
            [] => Facts::new(&code, &original.rom, entry)?.json(),
            _ => json!({}),
        };
        facts["problems"] = json!(problems);
        println!("{facts}");
    }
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
