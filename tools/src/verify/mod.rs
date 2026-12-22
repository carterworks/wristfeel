//! Checks hand-written functions against the original.

mod callers;
mod calls;
mod chain;
mod counts;
mod facts;
mod flags;
mod hardware;
mod leaf;
mod machine;
mod tables;

use std::fs;
use std::path::Path;

use anyhow::Result;
use ristar_translator::{Database, original_program, parse_hex};

use calls::Code;
use facts::Facts;

/// Prints what is known about each of the functions before any state of them is run.
pub fn print_facts(entries: &[&str]) -> Result<()> {
    let rom = fs::read("rom/ristar.md")?;
    let database = Database::from_repository(Path::new("."))?;
    let program = original_program(&rom, &database)?;
    let code = Code::new(&program, &database)?;
    for entry in entries {
        let facts = Facts::new(&code, &rom, parse_hex(entry)?)?;
        println!("{}", facts.json());
    }
    Ok(())
}

/// Prints, for every function, whether it may reach the hardware ports on some caller's path.
pub fn print_hardware() -> Result<()> {
    let database = Database::from_repository(Path::new("."))?;
    let program = original_program(&fs::read("rom/ristar.md")?, &database)?;
    let code = Code::new(&program, &database)?;
    for (entry, verdict) in hardware::verdicts(&code) {
        println!("{entry:06X} {verdict}");
    }
    Ok(())
}
