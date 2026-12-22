//! How the game's crate, and the harness, build the hand-written functions.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use anyhow::{Context, Result};
use ristar_translator::{hand_symbol, sync_lists};

use super::checkable::function_names;

const ROOT: &str = "lib.rs";

/// What a rewrite sees besides itself, in the game as in the harness.
const SHARED: [&str; 4] = [
    "build/gen/names.rs",
    "src/platform/cpu.rs",
    "src/platform/places.rs",
    "src/game/prelude.rs",
];

const REPLACEMENTS: &str = "src/game/replacements.txt";

const CRATE: &str =
    "--edition=2024 --crate-type=lib --crate-name=rewrite --emit=obj -Dwarnings -Ccodegen-units=1";
const OPTIMIZED: &str = "-Copt-level=3";
const CHECKED: &str = "-Copt-level=1 -Coverflow-checks=on -Cdebug-assertions=on -Cpasses=sancov-module \
    -Cllvm-args=-sanitizer-coverage-level=3 -Cllvm-args=-sanitizer-coverage-trace-pc-guard";

/// The harness has these too, for the original.
const HARNESS_TIMING: &str = r#"
mod harness {
    unsafe extern "C" {
        pub safe fn m68k_mulu_extra_cycles(factor: u16) -> i64;
        pub safe fn m68k_muls_extra_cycles(factor: u16) -> i64;
        pub safe fn m68k_divu_cycles(dividend: u32, divisor: u16) -> i64;
        pub safe fn m68k_divs_cycles(dividend: u32, divisor: u16) -> i64;
    }
}

pub use harness::{
    m68k_divs_cycles as divs_cycles, m68k_divu_cycles as divu_cycles,
    m68k_muls_extra_cycles as muls_extra_cycles, m68k_mulu_extra_cycles as mulu_extra_cycles,
};
"#;

/// Stands in for the platform: C-unwind, because the harness unwinds through a function that it stops.
const HARNESS_BUS: &str = r#"
use crate::cpu::Cpu;

mod harness {
    use crate::cpu::Cpu;
    unsafe extern "C-unwind" {
        pub safe fn rd8(address: u32) -> u8;
        pub safe fn rd16(address: u32) -> u16;
        pub safe fn rd32(address: u32) -> u32;
        pub safe fn wr8(address: u32, value: u8);
        pub safe fn wr16(address: u32, value: u16);
        pub safe fn wr32(address: u32, value: u32);
        pub safe fn m68k_sync(cpu: &Cpu, pc: u32) -> i32;
        pub safe fn verify_divide_by_zero(cpu: &Cpu, pc: u32) -> !;
    }
}

pub use harness::{
    rd8 as read_byte, rd16 as read_word, rd32 as read_long, wr8 as write_byte, wr16 as write_word,
    wr32 as write_long,
};

impl Cpu {
    pub(crate) fn catch_up(&self, pc: u32) -> bool {
        harness::m68k_sync(self, pc) != 0
    }

    pub(crate) fn stop(&self, pc: u32, _: &str) -> ! {
        harness::verify_divide_by_zero(self, pc)
    }
}
"#;

const HARNESS_CRATE: &str = r#"#![no_std]
extern crate self as ristar_platform;
pub mod bus;
pub mod cpu;
pub mod names { include!("names.rs"); }
pub mod places;
pub mod prelude;
pub mod timing;
"#;

fn source(entry: i64) -> PathBuf {
    PathBuf::from(format!("src/game/hand/fn_{entry:06X}.rs"))
}

/// The module of a function, and what the translator's C calls.
fn module(path: &str, entry: i64, name: &str, convention: &str) -> String {
    let symbol = hand_symbol(entry);
    format!(
        "#[forbid(unsafe_code)]\n#[path = \"{path}/fn_{entry:06X}.rs\"]\nmod fn_{entry:06x};\n\
         #[unsafe(no_mangle)]\npub extern \"{convention}\" fn {symbol}(cpu: &ristar_platform::cpu::Cpu) \
         -> bool {{\n    ristar_platform::cpu::is_jump(fn_{entry:06x}::{name}(cpu))\n}}\n"
    )
}

/// Prints build/gen/functions.rs: the functions that src/game/replacements.txt lists.
pub fn print_functions() -> Result<()> {
    let names = function_names()?;
    for entry in sync_lists(&fs::read_to_string(REPLACEMENTS)?)?.into_keys() {
        let name = names.get(&entry);
        let name = name.with_context(|| format!("db/names/functions.txt lacks {entry:06X}"))?;
        print!("{}", module("../../src/game/hand", entry, name, "C"));
    }
    Ok(())
}

/// Writes the harness's crate around a copy of the rewrite, and returns the rewrite's text.
pub fn write_crate(entry: i64, directory: &Path) -> Result<String> {
    let names = function_names()?;
    let name = names
        .get(&entry)
        .with_context(|| format!("add a name for {entry:06X} to db/names/functions.txt"))?;
    fs::create_dir_all(directory)?;
    fs::write(
        directory.join(ROOT),
        HARNESS_CRATE.to_string() + &module(".", entry, name, "C-unwind"),
    )?;
    fs::write(directory.join("bus.rs"), HARNESS_BUS)?;
    fs::write(directory.join("timing.rs"), HARNESS_TIMING)?;
    let rewrite = source(entry);
    for file in SHARED {
        let file = Path::new(file);
        let place = directory.join(file.file_name().context("a file has a name")?);
        fs::copy(file, place).with_context(|| file.display().to_string())?;
    }
    let text = fs::read_to_string(&rewrite).with_context(|| rewrite.display().to_string())?;
    fs::write(directory.join(format!("fn_{entry:06X}.rs")), &text)?;
    Ok(text)
}

/// Compiles the harness's crate as the game's crate is, or with every check that the compiler can add.
pub fn compile(directory: &Path, object: &Path, is_checked: bool) -> Result<Output> {
    let level = if is_checked { CHECKED } else { OPTIMIZED };
    let flags = [CRATE, level].into_iter().flat_map(str::split_whitespace);
    let mut command = Command::new("rustc");
    command
        .args(flags)
        .arg("-o")
        .arg(object)
        .arg(directory.join(ROOT));
    Ok(command.output()?)
}
