use std::fs;
use std::io::{BufRead, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::database::Database;
use crate::m68k_core::{EA, Insn, decode};
use crate::m68k_translate::{cycles, translate};
use crate::ramcode::read_blocks;
use crate::{game_module, z80};

const USAGE: &str =
    "usage: ristar-translator exact|decomp|z80|wasm ROM OUT, cycles OUT, or decode ROM";

/// Leaves an unchanged file alone, so that only what changed is compiled again.
fn write(path: &Path, contents: &[u8]) -> Result<()> {
    if fs::read(path).is_ok_and(|existing| existing == contents) {
        return Ok(());
    }
    fs::write(path, contents).with_context(|| path.display().to_string())
}

fn operand_json(operand: Option<EA>) -> String {
    let Some(ea) = operand else {
        return "null".to_string();
    };
    format!(
        r#"["{}",{},{},{},{},{},{}]"#,
        ea.mode.name(),
        ea.reg,
        ea.disp,
        ea.xreg,
        ea.xareg,
        ea.xlong,
        ea.value
    )
}

fn or_null<T: std::fmt::Debug>(value: Option<T>) -> String {
    value.map_or_else(|| "null".to_string(), |value| format!("{value:?}"))
}

fn instruction_json(insn: &Insn) -> String {
    format!(
        r#"[{},{},"{}",{},{},{},{},{},"{}",{},{},{}]"#,
        insn.addr,
        insn.length,
        insn.op.name(),
        insn.size,
        operand_json(insn.src),
        operand_json(insn.dst),
        or_null(insn.cond),
        or_null(insn.target),
        insn.flow.name(),
        or_null(insn.extra.to_mem),
        or_null(insn.extra.to_usp),
        or_null(insn.extra.regs.as_ref()),
    )
}

/// Answers each address on standard input with its instruction: the verifier has no decoder of its own.
fn answer_addresses(rom: &[u8]) -> Result<()> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let insn = decode(rom, line?.trim().parse()?);
        writeln!(out, "{}", instruction_json(&insn))?;
        out.flush()?;
    }
    Ok(())
}

pub fn run() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    if let ["cycles", out] = arguments[..] {
        return write(Path::new(out), cycles().as_bytes());
    }
    if let ["decode", rom] = arguments[..] {
        return answer_addresses(&fs::read(rom).with_context(|| rom.to_string())?);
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
            Ok(())
        }
        "z80" => write(out, z80::driver_source(&rom, &database)?.as_bytes()),
        "wasm" => write(out, &game_module::side_module(&rom, &database)?),
        _ => bail!(USAGE),
    }
}
