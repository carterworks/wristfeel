//! The commands behind `./dev`. Each runs from the root of the repository.

mod limits;
mod movies;
mod names;
mod notices;
mod parallel;
mod rom_leaks;
mod serve;
mod trap_to_db;
mod verify;

use std::path::Path;

use anyhow::{Result, bail};

const USAGE: &str = "usage: ristar-dev names c | names rust | functions | verify [--states N] [--seed N] [all | ADDR...] | next COUNT | sync-points ADDR | limits | rom-leaks | movies [--all | --record] | \
    serve [--port N] [--test-rom] [--plain-host] | notices | trap-to-db REPORT";

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        ["names", "c"] => names::print_for_c(),
        ["names", "rust"] => names::print_for_rust(),
        ["functions"] => verify::print_functions(),
        ["verify", ref arguments @ ..] => verify::run(arguments),
        ["next", count] => verify::print_next(count.parse()?),
        ["sync-points", entry] => verify::print_sync_points(entry),
        ["limits"] => limits::run(),
        ["rom-leaks"] => rom_leaks::run(),
        ["movies"] => movies::check(false),
        ["movies", "--all"] => movies::check(true),
        ["movies", "--record"] => movies::record(),
        ["serve", ref options @ ..] => serve::run(options),
        ["notices"] => notices::run(),
        ["trap-to-db", report] => trap_to_db::run(Path::new(report)),
        _ => bail!(USAGE),
    }
}
