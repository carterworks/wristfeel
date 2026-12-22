//! Builds a rewrite beside the original and compares the two from many starting states.

use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use ristar_translator::{RUST_PREFIX, parse_hex};

use super::calls::Code;
use super::checkable::{Checkable, sync_lists};
use super::in_rust;
use super::object::{self, Build};
use super::readability::{Rules, lines_from};
use super::{Original, case, registers};
use crate::parallel;

const WORK: &str = "build/work/verify";
const PLATFORM: &str = "src/platform";
const NAMES: &str = "build/gen/names.h";
/// The comparison itself, which cargo builds beside this program.
const COMPARISON: &str = "libristar_dev.a";
const HEADERS: [&str; 3] = ["m68k.h", "m68k_hand.h", "bus.h"];
const HAND_WRITTEN: &str = "src/game/hand";

const OPTIMIZED: &str = "-O2";
const SANITIZED: &str = "-O1 -fsanitize=undefined,address -fno-sanitize-recover=all";
const STRICT: &str = "-Wall -Wextra -Werror";
const HARNESS_MEMORY: &str = "-DM68K_BUS_EXTERN";
const COVERED: &str = "-g -fsanitize-coverage=trace-pc-guard";

const SECONDS: &str = "1800";
const LINES_SHOWN: usize = 300;
const CASE: &str = "case.json";

/// What `verify` was asked for.
struct Request {
    functions: Vec<i64>,
    states: u32,
    seed: u64,
}

impl Request {
    fn read(arguments: &[&str], replacements: &str) -> Result<Request> {
        let mut request = Request {
            functions: Vec::new(),
            states: 20000,
            seed: RandomState::new().hash_one(0),
        };
        let mut rest = arguments;
        loop {
            rest = match *rest {
                ["--states", states, ref rest @ ..] => {
                    request.states = states.parse()?;
                    rest
                }
                ["--seed", seed, ref rest @ ..] => {
                    request.seed = seed.parse()?;
                    rest
                }
                ["all"] => {
                    request.functions = sync_lists(replacements)?.into_keys().collect();
                    return Ok(request);
                }
                [] if request.functions.is_empty() => {
                    request.functions = changed()?;
                    return Ok(request);
                }
                [] => return Ok(request),
                [entry, ref rest @ ..] => {
                    request.functions.push(parse_hex(entry)?);
                    rest
                }
            };
        }
    }
}

/// The hand-written functions git sees as changed.
fn changed() -> Result<Vec<i64>> {
    let listed = Command::new("git")
        .args(["status", "--porcelain", "-uall", "--", HAND_WRITTEN])
        .output()?;
    let listed = succeeded("git status", &listed)?;
    let mut entries: Vec<i64> = Regex::new(r"fn_([0-9A-F]{6})\.")?
        .captures_iter(&listed)
        .map(|found| parse_hex(&found[1]))
        .collect::<Result<_, _>>()?;
    entries.sort_unstable();
    entries.dedup();
    Ok(entries)
}

fn succeeded(what: &str, output: &Output) -> Result<String> {
    ensure!(
        output.status.success(),
        "{what}:\n{}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8(output.stdout.clone())?)
}

/// Runs clang with `flags`, which are separated by spaces, and then `files`.
fn clang(flags: &[&str], files: &[&Path]) -> Result<String> {
    let flags = flags.iter().flat_map(|flags| flags.split_whitespace());
    let output = Command::new("clang").args(flags).args(files).output()?;
    succeeded("clang", &output)
}

fn compile(flags: &[&str], source: &Path, object: &Path) -> Result<()> {
    let flags: Vec<&str> = flags.iter().copied().chain(["-c"]).collect();
    clang(&flags, &[source, Path::new("-o"), object])?;
    Ok(())
}

/// Compiled from a copy, so that it can include nothing but what lies beside it or in WORK.
struct Rewrite {
    copy: PathBuf,
    /// What to compile, which for Rust is a crate around the copy.
    root: PathBuf,
    is_rust: bool,
    symbol: String,
}

impl Rewrite {
    fn copy(entry: i64, directory: &Path) -> Result<Rewrite> {
        let is_rust = in_rust::source(entry).exists();
        let extension = if is_rust { "rs" } else { "c" };
        let copy = directory.join(format!("fn_{entry:06X}.{extension}"));
        if is_rust {
            let root = in_rust::write_crate(entry, directory)?;
            let symbol = format!("{RUST_PREFIX}{entry:06X}");
            return Ok(Rewrite {
                copy,
                root,
                is_rust,
                symbol,
            });
        }
        let file = format!("{HAND_WRITTEN}/fn_{entry:06X}.c");
        fs::copy(&file, &copy).context(file)?;
        Ok(Rewrite {
            root: copy.clone(),
            copy,
            is_rust,
            symbol: format!("hand_{entry:06X}"),
        })
    }
}

struct Checker<'a> {
    original: &'a Original,
    code: &'a Code<'a>,
    checkable: Checkable<'a>,
    /// How the game itself is compiled, but for where its headers are.
    game_flags: String,
    names: String,
    request: Request,
}

/// How the comparison stops a function that does not return: it unwinds through it.
const UNWINDS: &str = "-fexceptions";

/// One of the two harnesses each function is run in.
struct Harness {
    name: &'static str,
    build: Build,
    flags: &'static str,
}

const HARNESSES: [Harness; 2] = [
    Harness {
        name: "harness",
        build: Build::Harness,
        flags: OPTIMIZED,
    },
    Harness {
        name: "sanitized harness",
        build: Build::Sanitized,
        flags: SANITIZED,
    },
];

impl Harness {
    fn file(&self, directory: &Path, name: &str) -> PathBuf {
        directory.join(format!("{name}-{}", self.name.replace(' ', "-")))
    }
}

impl Checker<'_> {
    /// Returns what the harness covered.
    fn check(&self, entry: i64) -> Result<String> {
        let problems = self.checkable.problems(entry);
        ensure!(problems.is_empty(), "not eligible: {}", problems.join("; "));
        let work = Path::new(WORK).join(format!("{entry:06X}"));
        fs::create_dir_all(work.join("source"))?;

        let rewrite = Rewrite::copy(entry, &work.join("source"))?;
        let text = self.read(entry, &rewrite)?;
        ensure!(text.problems.is_empty(), "{}", text.problems.join("\n"));

        let Original { rom, database, .. } = self.original;
        let seed = self.request.seed;
        let case = case::case(self.code, database, rom, entry, seed, &text.numbers)?;
        fs::write(work.join(CASE), serde_json::to_vec(&case)?)?;
        let translated = self.original.translated(entry)?;
        fs::write(
            work.join("original.c"),
            case::original_source(&translated, entry, &rewrite.symbol)?,
        )?;

        // One in Rust cannot tell the game's build from the harness's.
        if !rewrite.is_rust {
            self.compile_rewrite(&rewrite, Build::Game, &work.join("game.o"))?;
        }
        let run = |harness: &Harness| {
            self.run(harness, &rewrite, &work)
                .with_context(|| harness.name)
        };
        let covered = run(&HARNESSES[0])?;
        run(&HARNESSES[1])?;
        Ok(covered)
    }

    /// Applies the rules for the text of a rewrite.
    fn read(&self, entry: i64, rewrite: &Rewrite) -> Result<super::readability::Text> {
        let listed = sync_lists(&self.original.database.replacements)?.remove(&entry);
        let rules = Rules {
            entry,
            translated: &self.original.translated(entry)?,
            instructions: self.code.functions[&entry].insns.len(),
            registers: &registers(self.code.functions[&entry].insns.values()),
            sync: &listed.with_context(|| {
                format!(
                    "add '{entry:06X} {} sync=...' to src/game/replacements.txt",
                    rewrite.symbol
                )
            })?,
            names: &self.names,
        };
        let copy = &rewrite.copy;
        if rewrite.is_rust {
            return rules.read_rust(&fs::read_to_string(copy)?);
        }
        let expanded = clang(
            &[&self.game_flags, &format!("-I{WORK}/include -E")],
            &[copy],
        )?;
        let expanded = lines_from(&expanded, &copy.to_string_lossy())?;
        rules.read_c(&fs::read_to_string(copy)?, &expanded)
    }

    fn compile_rewrite(&self, rewrite: &Rewrite, build: Build, object: &Path) -> Result<()> {
        let include = format!("-I{WORK}/include");
        let game = self.game_flags.as_str();
        let flags = match build {
            Build::Game => [game, "-Werror", "", &include],
            Build::Harness => [
                game,
                "-Werror",
                &format!("{HARNESS_MEMORY} {UNWINDS}"),
                &include,
            ],
            Build::Sanitized => [
                SANITIZED,
                STRICT,
                &format!("{HARNESS_MEMORY} {COVERED} {UNWINDS}"),
                &include,
            ],
        };
        if rewrite.is_rust {
            let compiled = in_rust::compile(&rewrite.root, object, build == Build::Sanitized)?;
            succeeded("rustc", &compiled)?;
        } else {
            compile(&flags, &rewrite.copy, object)?;
        }
        let problems = object::problems(&fs::read(object)?, &rewrite.symbol, build)?;
        ensure!(
            problems.is_empty(),
            "the compiled rewrite {}",
            problems.join("; ")
        );
        Ok(())
    }

    fn run(&self, harness: &Harness, rewrite: &Rewrite, work: &Path) -> Result<String> {
        let object = harness.file(work, "rewrite.o");
        self.compile_rewrite(rewrite, harness.build, &object)?;
        let include = format!("-I{PLATFORM}");
        let flags = [
            harness.flags,
            HARNESS_MEMORY,
            UNWINDS,
            "-std=c11 -w",
            &include,
        ];
        let original = harness.file(work, "original.o");
        compile(&flags, &work.join("original.c"), &original)?;
        let comparison = std::env::current_exe()?.with_file_name(COMPARISON);
        let binary = harness.file(work, "compare");
        let files = [&object, &original, &comparison].map(PathBuf::as_path);
        let output = [Path::new("-lm"), Path::new("-o"), &binary];
        clang(&[harness.flags], &[&files[..], &output].concat())?;

        let Request { states, seed, .. } = self.request;
        let output = Command::new("timeout")
            .arg(SECONDS)
            .arg(&binary)
            .arg(work.join(CASE))
            .args([seed.to_string(), states.to_string()])
            .env("ASAN_OPTIONS", "detect_leaks=0:abort_on_error=1")
            .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=0")
            .output()?;
        judge(&output)
    }
}

/// Turns the harness's report into what it covered, or into why it failed.
fn judge(output: &Output) -> Result<String> {
    ensure!(
        output.status.code() != Some(124),
        "ran for {SECONDS} seconds: the rewrite may never end"
    );
    let report = [&output.stdout[..], &output.stderr[..]].concat();
    let report = String::from_utf8_lossy(&report);
    let (results, details): (Vec<&str>, Vec<&str>) =
        report.lines().partition(|line| line.starts_with("RESULT "));
    let details = details[..details.len().min(LINES_SHOWN)].join("\n");
    let Some(result) = results.last() else {
        bail!("stopped with {}\n{details}", output.status);
    };
    let field = |name: &str| {
        let start = format!("{name}=");
        let mut fields = result.split_whitespace();
        fields
            .find_map(|field| field.strip_prefix(&start))
            .unwrap_or("?")
            .to_string()
    };
    ensure!(
        output.status.success() && field("status") == "PASS",
        "{}\n{details}",
        field("reason")
    );
    Ok(format!(
        "states={} coverage={}/{} edges={}/{} rarest_edge={}",
        field("valid"),
        field("insns"),
        field("insns_total"),
        field("edges"),
        field("edges_total"),
        field("rarest_edge")
    ))
}

/// Compares hand-written functions with the original: `all`, those named, or those git sees as changed.
pub fn run(arguments: &[&str]) -> Result<()> {
    let original = Original::read()?;
    let request = Request::read(arguments, &original.database.replacements)?;
    let game_flags =
        std::env::var("GAME_CFLAGS").context("GAME_CFLAGS: run this through ./dev verify")?;
    let game_flags = game_flags
        .split_whitespace()
        .filter(|flag| !flag.starts_with("-I"));
    let code = Code::new(&original.program, &original.database)?;
    let checker = Checker {
        original: &original,
        code: &code,
        checkable: Checkable::new(&code, original.rom.len()),
        game_flags: game_flags.collect::<Vec<_>>().join(" "),
        names: fs::read_to_string(NAMES)?,
        request,
    };

    let include = Path::new(WORK).join("include");
    fs::create_dir_all(&include)?;
    for header in HEADERS {
        fs::copy(Path::new(PLATFORM).join(header), include.join(header))?;
    }
    fs::copy(NAMES, include.join("names.h"))?;

    let functions = &checker.request.functions;
    let seed = checker.request.seed;
    let passed = parallel::map(functions, parallel::jobs(), |&entry| {
        let started = Instant::now();
        let result = checker.check(entry);
        let seconds = started.elapsed().as_secs_f32();
        match &result {
            Ok(covered) => println!("PASS: verify {entry:06X} {covered} seed={seed} {seconds:.1}s"),
            Err(problem) => println!("FAIL: verify {entry:06X} seed={seed} {problem:#}"),
        }
        result.is_ok()
    });
    let failed = passed.iter().filter(|passed| !**passed).count();
    ensure!(
        failed == 0,
        "{failed} of {} functions failed",
        functions.len()
    );
    println!("PASS: verify functions={}", functions.len());
    Ok(())
}
