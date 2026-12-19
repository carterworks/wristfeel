//! `ristar-translate`: the command line of `tools/translate.py`.
//!
//! Translates the whole game image into C, one function per 68000 function,
//! and writes the game tree (`--out`), `functions.json`, `deferred.txt`, the
//! report, and the record-all tree for the verifier (by default
//! `<parent of --out>/verify/gen`). Output, messages and exit codes are the
//! Python tool's.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::process::ExitCode;
use std::thread;
use std::time::Instant;

use m68k_analysis::python::{parse_int, repr_str};
use m68k_analysis::{DB_FILES, Db, join_path};
use m68k_core::Image;
use m68k_translate::{
    ErrorKind, GeneratedTree, PcHighs, REPORT_FILE, SegmentSpec, TranslateError, read_replacements,
    translate, universal_newlines,
};
use z80::cli::{OptSpec, Parser, os_error, unicode_decode_error};

const USAGE: &str = "usage: translate.py [-h] --rom ROM [--db DB] [--out OUT]
                    [--verify-out VERIFY_OUT] [--segment SEGMENT]
                    [--replacements REPLACEMENTS] [--no-hand] [--quiet]
";

const HELP: &str = "usage: translate.py [-h] --rom ROM [--db DB] [--out OUT]
                    [--verify-out VERIFY_OUT] [--segment SEGMENT]
                    [--replacements REPLACEMENTS] [--no-hand] [--quiet]

translate the 68000 image to C

options:
  -h, --help            show this help message and exit
  --rom ROM
  --db DB
  --out OUT
  --verify-out VERIFY_OUT
  --segment SEGMENT
  --replacements REPLACEMENTS
  --no-hand
  --quiet
";

const OPTIONS: &[OptSpec] = &[
    OptSpec::required("--rom"),
    OptSpec::value("--db"),
    OptSpec::value("--out"),
    OptSpec::value("--verify-out"),
    OptSpec::value("--segment"),
    OptSpec::value("--replacements"),
    OptSpec::flag("--no-hand"),
    OptSpec::flag("--quiet"),
];

const PARSER: Parser = Parser::new("translate.py", USAGE, HELP, OPTIONS);

/// Threads used when `RAYON_NUM_THREADS` does not set the share (AGENTS
/// rule 10).
const DEFAULT_MAX_THREADS: usize = 4;

struct Options {
    rom: String,
    db: String,
    out: String,
    verify_out: Option<String>,
    segments: Vec<String>,
    replacements: Option<String>,
    no_hand: bool,
    quiet: bool,
}

/// The `--segment` values in order. argparse appends them, but the shared
/// parser keeps an option's last value only, so each word is parsed again,
/// alone and then with the word after it. Called once the whole command line
/// has parsed, so a word that parses as an option is one.
fn segment_values(argv: &[String]) -> Vec<String> {
    let probe = |words: &[String]| {
        let mut words = words.to_vec();
        words.extend(["--rom".to_string(), String::new()]);
        PARSER
            .parse(&words)
            .ok()
            .and_then(|args| args.value("--segment").map(str::to_string))
    };
    (0..argv.len())
        .filter_map(|index| {
            probe(&argv[index..=index]).or_else(|| probe(&argv[index..argv.len().min(index + 2)]))
        })
        .collect()
}

/// Parses `argv` as argparse does.
fn parse_options(argv: &[String]) -> Result<Options, z80::cli::Exit> {
    let args = PARSER.parse(argv)?;
    Ok(Options {
        rom: args.value("--rom").unwrap_or_default().to_string(),
        db: args.value("--db").unwrap_or("db").to_string(),
        out: args.value("--out").unwrap_or("build/gen").to_string(),
        verify_out: args.value("--verify-out").map(str::to_string),
        segments: segment_values(argv),
        replacements: args.value("--replacements").map(str::to_string),
        no_hand: args.flag("--no-hand"),
        quiet: args.flag("--quiet"),
    })
}

fn os_failure(error: &io::Error, path: &str) -> TranslateError {
    os_error(error, path).into()
}

fn read_bytes(path: &str) -> Result<Vec<u8>, TranslateError> {
    fs::read(path).map_err(|error| os_failure(&error, path))
}

fn decode(data: Vec<u8>) -> Result<String, TranslateError> {
    String::from_utf8(data)
        .map_err(|error| unicode_decode_error(error.as_bytes(), &error.utf8_error()).into())
}

/// Reads `path` as Python's `open(path, "r", encoding="utf-8")` does; a
/// missing file is `None`.
fn read_text(path: &str) -> Result<Option<String>, TranslateError> {
    match fs::read(path) {
        Ok(data) => Ok(Some(universal_newlines(&decode(data)?))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(os_failure(&error, path)),
    }
}

fn read_db(directory: &str) -> Result<Db, TranslateError> {
    let mut texts = Vec::with_capacity(DB_FILES.len());
    for name in DB_FILES {
        texts.push(read_text(&join_path(directory, name))?);
    }
    let [entries, indirect, indirect_sites, names]: [Option<String>; 4] =
        texts.try_into().expect("one text per database file");
    Ok(Db {
        dir: directory.to_string(),
        entries,
        indirect,
        indirect_sites,
        names,
    })
}

/// `os.path.split`.
fn split_path(path: &str) -> (&str, &str) {
    let cut = path.rfind('/').map_or(0, |index| index + 1);
    let (head, tail) = path.split_at(cut);
    let trimmed = head.trim_end_matches('/');
    if trimmed.is_empty() {
        (head, tail)
    } else {
        (trimmed, tail)
    }
}

/// `os.makedirs(name, exist_ok=True)`, step for step, so that the failing
/// path in an error is Python's.
fn make_dirs(name: &str) -> Result<(), TranslateError> {
    let (mut head, mut tail) = split_path(name);
    if tail.is_empty() {
        (head, tail) = split_path(head);
    }
    if !head.is_empty() && !tail.is_empty() && fs::metadata(head).is_err() {
        if let Err(error) = make_dirs(head)
            && error.kind() != ErrorKind::FileExistsError
        {
            return Err(error);
        }
        if tail == "." {
            return Ok(());
        }
    }
    match fs::create_dir(name) {
        Ok(()) => Ok(()),
        Err(_) if fs::metadata(name).is_ok_and(|metadata| metadata.is_dir()) => Ok(()),
        Err(error) => Err(os_failure(&error, name)),
    }
}

/// Writes `text` unless the file already holds it (`write_text`), through a
/// temporary file, so that an unchanged file keeps its time stamp and only
/// what changed is compiled again.
fn write_text(path: &str, text: &str) -> Result<(), TranslateError> {
    match fs::read(path) {
        Ok(existing) => {
            if decode(existing)? == text {
                return Ok(());
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(os_failure(&error, path)),
    }
    let temporary = format!("{path}.tmp");
    fs::write(&temporary, text).map_err(|error| os_failure(&error, &temporary))?;
    fs::rename(&temporary, path).map_err(|error| {
        let failure = os_failure(&error, &temporary);
        TranslateError::new(
            failure.kind(),
            format!("{} -> {}", failure.message(), repr_str(path)),
        )
    })
}

/// Whether `character` matches Python's `\d` in a text pattern: a Unicode
/// decimal digit, which is exactly what `int()` accepts as one digit.
fn is_decimal_digit(character: char) -> bool {
    let mut buffer = [0u8; 4];
    !matches!(character, '_' | '+' | '-')
        && parse_int(character.encode_utf8(&mut buffer), 10).is_ok()
}

/// Whether `name` matches `gen_\d{3}\.c`.
fn is_function_file(name: &str) -> bool {
    name.strip_prefix("gen_")
        .and_then(|rest| rest.strip_suffix(".c"))
        .is_some_and(|digits| digits.chars().count() == 3 && digits.chars().all(is_decimal_digit))
}

fn remove_stale(directory: &str, kept: &BTreeSet<&str>) -> Result<(), TranslateError> {
    let listing = fs::read_dir(directory).map_err(|error| os_failure(&error, directory))?;
    for item in listing {
        let item = item.map_err(|error| os_failure(&error, directory))?;
        let Ok(name) = item.file_name().into_string() else {
            continue;
        };
        if is_function_file(&name) && !kept.contains(name.as_str()) {
            let path = join_path(directory, &name);
            fs::remove_file(&path).map_err(|error| os_failure(&error, &path))?;
        }
    }
    Ok(())
}

fn write_tree(
    directory: &str,
    tree: &GeneratedTree,
    report: Option<&str>,
) -> Result<(), TranslateError> {
    if directory.is_empty() {
        return Err(TranslateError::new(
            ErrorKind::FileNotFoundError,
            "[Errno 2] No such file or directory: ''",
        ));
    }
    make_dirs(directory)?;
    write_text(
        &join_path(directory, tree.header.name()),
        tree.header.contents(),
    )?;
    for file in &tree.function_files {
        write_text(&join_path(directory, file.name()), file.contents())?;
    }
    let kept: BTreeSet<&str> = tree.function_files.iter().map(|file| file.name()).collect();
    remove_stale(directory, &kept)?;
    for file in &tree.support {
        write_text(&join_path(directory, file.name()), file.contents())?;
    }
    if let Some(report) = report {
        let path = join_path(directory, REPORT_FILE);
        fs::write(&path, report).map_err(|error| os_failure(&error, &path))?;
    }
    Ok(())
}

/// `os.path.normpath`.
fn normpath(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let initial_slashes = if path.starts_with("//") && !path.starts_with("///") {
        2
    } else if path.starts_with('/') {
        1
    } else {
        0
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        let climbs_out = part == ".." && (initial_slashes > 0 || !parts.is_empty());
        if climbs_out && parts.last().is_some_and(|last| *last != "..") {
            parts.pop();
        } else if !(climbs_out && parts.is_empty()) {
            parts.push(part);
        }
    }
    let joined = format!("{}{}", "/".repeat(initial_slashes), parts.join("/"));
    if joined.is_empty() {
        ".".to_string()
    } else {
        joined
    }
}

/// `<parent of abspath(out)>/verify/gen` (`default_verify_out`).
fn default_verify_out(out: &str) -> Result<String, TranslateError> {
    let absolute = if out.starts_with('/') {
        normpath(out)
    } else {
        let cwd = env::current_dir().map_err(|error| os_failure(&error, "."))?;
        normpath(&join_path(&cwd.to_string_lossy(), out))
    };
    let parent = split_path(&absolute).0;
    Ok(join_path(&join_path(parent, "verify"), "gen"))
}

fn run(options: &Options) -> Result<String, TranslateError> {
    let rom = read_bytes(&options.rom)?;
    let mut image = Image::from_rom(&rom)?;
    let mut explicit_highs = PcHighs::new();
    for text in &options.segments {
        let spec = SegmentSpec::parse(text)?;
        let data = read_bytes(spec.file())?;
        spec.add_to(&mut image, &data, &mut explicit_highs)?;
    }
    let path = options.replacements.as_deref().unwrap_or_default();
    let text = if path.is_empty() {
        None
    } else {
        read_text(path)?
    };
    let replacements = read_replacements(path, text.as_deref(), &image, options.no_hand)?;
    let db = read_db(&options.db)?;
    let translation = translate(image, &explicit_highs, &replacements, &db)?;
    let verify_out = match &options.verify_out {
        Some(path) => path.clone(),
        None => default_verify_out(&options.out)?,
    };
    write_tree(&options.out, &translation.game, Some(&translation.report))?;
    write_tree(&verify_out, &translation.verify, None)?;
    Ok(translation.report)
}

fn thread_count() -> usize {
    let share = env::var("RAYON_NUM_THREADS")
        .ok()
        .and_then(|text| text.parse::<usize>().ok())
        .filter(|&count| count > 0);
    share.unwrap_or_else(|| {
        thread::available_parallelism()
            .map_or(1, NonZeroUsize::get)
            .min(DEFAULT_MAX_THREADS)
    })
}

fn main() -> ExitCode {
    let argv: Vec<String> = env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let options = match parse_options(&argv) {
        Ok(options) => options,
        Err(exit) => {
            print!("{}", exit.stdout());
            eprint!("{}", exit.stderr());
            return ExitCode::from(exit.code());
        }
    };
    // Building the global pool only fails when it already exists, which it
    // cannot at the start of main; the default pool would then be used.
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(thread_count())
        .build_global();
    let started = Instant::now();
    let mut stdout = io::stdout().lock();
    let printed = match run(&options) {
        Ok(_) if options.quiet => Ok(ExitCode::SUCCESS),
        Ok(report) => writeln!(
            stdout,
            "{report}generation time: {:.2} s",
            started.elapsed().as_secs_f64()
        )
        .map(|()| ExitCode::SUCCESS),
        Err(error) => writeln!(stdout, "{}", error.fail_line()).map(|()| ExitCode::from(1)),
    };
    printed.unwrap_or(ExitCode::from(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(text: &str) -> Vec<String> {
        text.split(' ').map(String::from).collect()
    }

    #[test]
    fn segments_accumulate_and_defaults_apply() {
        let options = parse_options(&argv(
            "--rom r.md --segment A:a --seg=B:b --segment=C:c --segment D:d --no-hand",
        ))
        .expect("valid");

        assert_eq!(options.segments, ["A:a", "B:b", "C:c", "D:d"]);
        assert_eq!(
            (options.db.as_str(), options.out.as_str()),
            ("db", "build/gen")
        );
        assert!(options.no_hand && !options.quiet);
        assert_eq!(options.verify_out, None);
    }

    #[test]
    fn argparse_errors_exit_two() {
        let exit = parse_options(&argv("--r x")).err().expect("ambiguous");

        assert_eq!(exit.code(), 2);
        assert!(
            exit.stderr()
                .ends_with("error: ambiguous option: --r could match --rom, --replacements\n")
        );
    }

    #[test]
    fn function_file_names_follow_the_python_pattern() {
        assert!(is_function_file("gen_000.c"));
        assert!(is_function_file("gen_\u{661}\u{662}\u{663}.c"));
        assert!(!is_function_file("gen_0000.c"));
        assert!(!is_function_file("gen_00_.c"));
        assert!(!is_function_file("gen_functab.c"));
    }

    #[test]
    fn paths_normalize_like_posixpath() {
        assert_eq!(normpath("/a/./b//c/../d/"), "/a/b/d");
        assert_eq!(normpath("//a/.."), "//");
        assert_eq!(normpath("a/../../b"), "../b");
        assert_eq!(normpath("/.."), "/");
        assert_eq!(split_path("/x/y/"), ("/x/y", ""));
        assert_eq!(split_path("/y"), ("/", "y"));
        assert_eq!(split_path("y"), ("", "y"));
    }

    #[test]
    fn default_verify_tree_sits_beside_the_game_tree() {
        assert_eq!(
            default_verify_out("/w/build/gen/").expect("absolute"),
            "/w/build/verify/gen"
        );
    }
}
