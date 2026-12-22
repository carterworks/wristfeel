//! Builds a rewrite beside the original and compares the two from many starting states.

use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use ristar_translator::parse_hex;

use super::calls::Code;
use super::checkable::{Checkable, sync_lists};
use super::object::{self, Build};
use super::readability::{Rules, lines_from};
use super::{Original, case, registers};
use crate::parallel;

const WORK: &str = "build/work/verify";
const PLATFORM: &str = "src/platform";
const NAMES: &str = "build/gen/names.h";
const HARNESS: &str = "tools/verify/harness.c";
const HEADERS: [&str; 3] = ["m68k.h", "m68k_hand.h", "bus.h"];
const HAND_WRITTEN: &str = "src/game/hand";

const OPTIMIZED: &str = "-O2";
const SANITIZED: &str = "-O1 -fsanitize=undefined,address -fno-sanitize-recover=all";
const STRICT: &str = "-Wall -Wextra -Werror";
const HARNESS_MEMORY: &str = "-DM68K_BUS_EXTERN";
const COVERED: &str = "-g -fsanitize-coverage=trace-pc-guard";

const SECONDS: &str = "1800";
const LINES_SHOWN: usize = 300;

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
            // The harness reads a signed number.
            seed: RandomState::new().hash_one(0) >> 1,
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

struct Checker<'a> {
    original: &'a Original,
    code: &'a Code<'a>,
    checkable: Checkable<'a>,
    /// How the game itself is compiled, but for where its headers are.
    game_flags: String,
    names: String,
    request: Request,
}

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

        // Compiled from a copy, so that it can include nothing but the headers in WORK.
        let file = format!("fn_{entry:06X}.c");
        let copy = work.join("source").join(&file);
        fs::copy(Path::new(HAND_WRITTEN).join(&file), &copy).context(file)?;
        let text = self.read(entry, &copy)?;
        ensure!(text.problems.is_empty(), "{}", text.problems.join("\n"));

        let Original { rom, database, .. } = self.original;
        let seed = self.request.seed;
        let header = case::header(self.code, database, rom, entry, seed, &text.numbers)?;
        fs::write(work.join("case_data.h"), header)?;
        let translated = self.original.translated(entry)?;
        fs::write(work.join("original.c"), case::original_source(&translated)?)?;

        self.compile_rewrite(entry, &copy, Build::Game, &work.join("game.o"))?;
        let run = |harness: &Harness| {
            self.run(harness, entry, &work)
                .with_context(|| harness.name)
        };
        let covered = run(&HARNESSES[0])?;
        run(&HARNESSES[1])?;
        Ok(covered)
    }

    /// Applies the rules for the text of a rewrite.
    fn read(&self, entry: i64, copy: &Path) -> Result<super::readability::Text> {
        let listed = sync_lists(&self.original.database.replacements)?.remove(&entry);
        let rules = Rules {
            entry,
            translated: &self.original.translated(entry)?,
            instructions: self.code.functions[&entry].insns.len(),
            registers: &registers(self.code.functions[&entry].insns.values()),
            sync: &listed.with_context(|| {
                format!("add '{entry:06X} hand_{entry:06X} sync=...' to src/game/replacements.txt")
            })?,
            names: &self.names,
        };
        let expanded = clang(
            &[&self.game_flags, &format!("-I{WORK}/include -E")],
            &[copy],
        )?;
        let expanded = lines_from(&expanded, &copy.to_string_lossy())?;
        rules.read(&fs::read_to_string(copy)?, &expanded)
    }

    fn compile_rewrite(&self, entry: i64, copy: &Path, build: Build, object: &Path) -> Result<()> {
        let include = format!("-I{WORK}/include");
        let game = self.game_flags.as_str();
        let flags = match build {
            Build::Game => [game, "-Werror", "", &include],
            Build::Harness => [game, "-Werror", HARNESS_MEMORY, &include],
            Build::Sanitized => [
                SANITIZED,
                STRICT,
                &format!("{HARNESS_MEMORY} {COVERED}"),
                &include,
            ],
        };
        compile(&flags, copy, object)?;
        let problems = object::problems(&fs::read(object)?, &format!("hand_{entry:06X}"), build)?;
        ensure!(
            problems.is_empty(),
            "the compiled rewrite {}",
            problems.join("; ")
        );
        Ok(())
    }

    fn run(&self, harness: &Harness, entry: i64, work: &Path) -> Result<String> {
        let copy = work.join(format!("source/fn_{entry:06X}.c"));
        let rewrite = harness.file(work, "rewrite.o");
        self.compile_rewrite(entry, &copy, harness.build, &rewrite)?;
        let include = format!("-I{PLATFORM} -I{}", work.display());
        let flags = [harness.flags, HARNESS_MEMORY, "-std=c11", &include];
        let original = harness.file(work, "original.o");
        compile(
            &[&flags[..], &["-w"]].concat(),
            &work.join("original.c"),
            &original,
        )?;
        let comparison = harness.file(work, "harness.o");
        compile(
            &[&flags[..], &[STRICT]].concat(),
            Path::new(HARNESS),
            &comparison,
        )?;
        let bus = harness.file(Path::new(WORK), "bus.o");
        let binary = harness.file(work, "compare");
        let files = [&rewrite, &original, &bus, &comparison].map(PathBuf::as_path);
        let output = [Path::new("-o"), &binary];
        clang(&[harness.flags], &[&files[..], &output].concat())?;

        let Request { states, seed, .. } = self.request;
        let output = Command::new("timeout")
            .arg(SECONDS)
            .arg(&binary)
            .arg("rom/ristar.md")
            .args([
                seed.to_string(),
                states.to_string(),
                (states / 1000).max(2).to_string(),
            ])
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
    for harness in &HARNESSES {
        let flags = [harness.flags, HARNESS_MEMORY, "-std=c11 -w"];
        let bus = harness.file(Path::new(WORK), "bus.o");
        compile(&flags, &Path::new(PLATFORM).join("bus.c"), &bus)?;
    }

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
