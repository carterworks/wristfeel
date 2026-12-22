//! Checks hand-written functions against the original.

mod calls;
mod hardware;
mod tables;

use std::fs;
use std::path::Path;

use anyhow::Result;
use ristar_translator::{Database, original_program};

use calls::Code;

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
