use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::database::Database;
use crate::m68k_translate::{cycles, translate};
use crate::ramcode::read_blocks;
use crate::{game_module, z80};

const USAGE: &str =
    "usage: ristar-translator exact|decomp|z80|wasm ROM OUT, or ristar-translator cycles OUT";

/// Leaves an unchanged file alone, so that only what changed is compiled again.
fn write(path: &Path, contents: &[u8]) -> Result<()> {
    if fs::read(path).is_ok_and(|existing| existing == contents) {
        return Ok(());
    }
    fs::write(path, contents).with_context(|| path.display().to_string())
}

pub fn run() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    if let ["cycles", out] = arguments[..] {
        return write(Path::new(out), cycles().as_bytes());
    }
    let [mode, rom, out] = arguments[..] else {
        bail!(USAGE);
    };
    let rom = fs::read(rom).with_context(|| rom.to_string())?;
    let database = Database::from_repository(Path::new("."))?;
    let out = Path::new(out);
    match mode {
        "exact" | "decomp" => {
            let translation = translate(&rom, &database, mode == "decomp")?;
            fs::create_dir_all(out)?;
            for (name, contents) in &translation.files {
                write(&out.join(name), contents.as_bytes())?;
            }
            for block in read_blocks(&database.ramcode)? {
                let name = format!("ramcode_{}.bin", block.name);
                write(&out.join(name), &block.decompress(&rom)?)?;
            }
            println!("translated {} functions", translation.functions);
            Ok(())
        }
        "z80" => write(out, z80::driver_source(&rom, &database)?.as_bytes()),
        "wasm" => write(out, &game_module::side_module(&rom, &database)?),
        _ => bail!(USAGE),
    }
}
