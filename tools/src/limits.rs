//! Keeps the repository small. When a limit is in the way, delete something: only the owner raises one.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Result, ensure};
use regex::bytes::Regex;

const TOP_LEVEL: &str = ".clang-format .clang-tidy .github .gitignore AGENTS.md CLAUDE.md LICENSE LICENSES \
    Makefile README.md THIRD_PARTY.md db dev flake.lock flake.nix movies play rom ruff.toml src tests tools translator web";
const DOCUMENTS: [(&str, usize); 4] = [
    ("AGENTS.md", 60),
    ("CLAUDE.md", 1),
    ("README.md", 40),
    ("THIRD_PARTY.md", 20),
];
// These grow with the decompilation, or are data.
const NOT_CODE: [&str; 6] = [
    "src/game/",
    "movies/",
    "db/",
    "LICENSE",
    "translator/Cargo.lock",
    "flake.lock",
];
const TOTAL_LINES: usize = 38000;
const FILE_LINES: usize = 1000;
// Lower a number when its file shrinks, and drop the line at FILE_LINES.
const LONG_FILES: [(&str, usize); 5] = [
    ("tools/verify/leaf.py", 5676),
    ("tools/verify/harness.c", 3618),
    ("translator/src/wasm_emit/parse.rs", 2513),
    ("tools/verify/hardware.py", 1314),
    ("translator/src/wasm_emit/codegen.rs", 1083),
];
// Fix what a check finds. Silencing it is the owner's decision.
const SILENCED: &str =
    r"NOLINT|ast-grep-ignore|clang-format off|rustfmt::skip|#!?\[(allow|expect)\(";

fn git(arguments: &[&str]) -> Result<String> {
    let output = Command::new("git").args(arguments).output()?;
    ensure!(
        output.status.success(),
        "git {}: {}",
        arguments[0],
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

/// What git tracks or would add.
pub fn repository_files() -> Result<Vec<String>> {
    let listed = git(&[
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ])?;
    let names = listed
        .split_terminator('\0')
        .filter(|name| Path::new(name).is_file());
    Ok(names.map(str::to_string).collect())
}

fn limit_of(limits: &[(&str, usize)], name: &str) -> Option<usize> {
    limits
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, limit)| *limit)
}

fn is_code(name: &str) -> bool {
    !NOT_CODE.iter().any(|start| name.starts_with(start))
}

fn problems(name: &str, lines: usize) -> Vec<String> {
    let mut problems = Vec::new();
    let top = name.split('/').next().unwrap_or(name);
    if !TOP_LEVEL.split_whitespace().any(|allowed| allowed == top) {
        problems.push("a new top-level entry".to_string());
    }
    let mut limit = is_code(name).then(|| limit_of(&LONG_FILES, name).unwrap_or(FILE_LINES));
    if [".md", ".rst", ".adoc"]
        .iter()
        .any(|end| name.ends_with(end))
    {
        limit = limit_of(&DOCUMENTS, name);
        if limit.is_none() {
            problems.push("put this in names, types and checks, not in a document".to_string());
        }
    }
    if let Some(limit) = limit.filter(|limit| lines > *limit) {
        problems.push(format!("{lines} lines, at most {limit}"));
    }
    problems
}

pub fn run() -> Result<()> {
    let silenced = Regex::new(SILENCED)?;
    let mut found = Vec::new();
    let mut total = 0;
    for name in repository_files()? {
        let contents = fs::read(&name)?;
        let lines = contents.iter().filter(|byte| **byte == b'\n').count();
        total += if is_code(&name) { lines } else { 0 };
        let mut problems = problems(&name, lines);
        if name != "tools/src/limits.rs" && silenced.is_match(&contents) {
            problems.push("silences a check".to_string());
        }
        found.extend(
            problems
                .into_iter()
                .map(|problem| format!("{name}: {problem}")),
        );
    }
    if total > TOTAL_LINES {
        found.push(format!(
            "{total} lines of code, tests and tools, at most {TOTAL_LINES}"
        ));
    }
    ensure!(
        found.is_empty(),
        "{}\nFAIL: limits, delete something first",
        found.join("\n")
    );
    println!("PASS: limits, {total} of {TOTAL_LINES} lines");
    let worktrees = git(&["worktree", "list"])?.lines().count();
    if worktrees > 10 {
        println!("{worktrees} worktrees: remove the merged ones with `git worktree remove`");
    }
    Ok(())
}
