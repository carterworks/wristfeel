//! tools/z80/translate.py in Rust: the same command line, files, output and
//! exit codes.  This file does the file system and process work; everything
//! else is the z80 library.

use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use anyhow::Context;
use z80::analysis::analyze;
use z80::cli::{Args, OptSpec, Parser, os_error, unicode_decode_error};
use z80::pycompat::{Uncaught, parse_int, path_join};
use z80::translate::{
    TranslateError, TranslateResult, coverage_line, entries_as_addresses, extract_image,
    generate_coverage, generate_driver, generate_one, parse_entries, parse_hex_bytes,
    parse_image_txt, parse_selfmod, summary, validate_selfmod,
};

const USAGE: &str = "usage: tools/z80/translate.py [-h] [--rom ROM] [--db DB] [--out OUT]
                              [--gen GEN] [--one ONE] [--at AT] [--name NAME]
                              [--coverage] [--quiet]
";

const HELP: &str = "usage: tools/z80/translate.py [-h] [--rom ROM] [--db DB] [--out OUT]
                              [--gen GEN] [--one ONE] [--at AT] [--name NAME]
                              [--coverage] [--quiet]

options:
  -h, --help   show this help message and exit
  --rom ROM
  --db DB
  --out OUT
  --gen GEN
  --one ONE
  --at AT
  --name NAME
  --coverage
  --quiet
";

const PARSER: Parser = Parser::new(
    "tools/z80/translate.py",
    USAGE,
    HELP,
    &[
        OptSpec::value("--rom"),
        OptSpec::value("--db"),
        OptSpec::value("--out"),
        OptSpec::value("--gen"),
        OptSpec::value("--one"),
        OptSpec::value("--at"),
        OptSpec::value("--name"),
        OptSpec::flag("--coverage"),
        OptSpec::flag("--quiet"),
    ],
);

/// What the process prints and the code it exits with.
#[derive(Debug, Default, PartialEq, Eq)]
struct Reply {
    stdout: String,
    stderr: String,
    code: u8,
}

fn value<'a>(args: &'a Args, name: &str, default: &'a str) -> &'a str {
    args.value(name).unwrap_or(default)
}

/// `open(path, encoding="utf-8").read()`, with FileNotFoundError reported as
/// translate.py reports it for the db files.
fn read_db_text(path: &str) -> TranslateResult<String> {
    let data = fs::read(path).map_err(|error| {
        if error.raw_os_error() == Some(2) {
            TranslateError::Fail(format!("missing {path}"))
        } else {
            TranslateError::Uncaught(os_error(&error, path))
        }
    })?;
    match String::from_utf8(data) {
        Ok(text) => Ok(text),
        Err(error) => Err(TranslateError::Uncaught(unicode_decode_error(
            error.as_bytes(),
            &error.utf8_error(),
        ))),
    }
}

fn makedirs(path: &str) -> Result<(), Uncaught> {
    if path.is_empty() {
        return Err(os_error(&io::Error::from_raw_os_error(2), path));
    }
    fs::create_dir_all(path).map_err(|error| os_error(&error, path))
}

fn write_file(path: &str, contents: &str) -> Result<(), Uncaught> {
    fs::write(path, contents).map_err(|error| os_error(&error, path))
}

/// `os.path.dirname(os.path.abspath(path))`.
fn absolute_dirname(path: &str) -> Result<String, Uncaught> {
    let joined = if path.starts_with('/') {
        path.to_string()
    } else {
        let cwd = std::env::current_dir().map_err(|error| os_error(&error, "."))?;
        format!("{}/{path}", cwd.to_string_lossy())
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.pop();
    Ok(format!("/{}", parts.join("/")))
}

fn write_beside(out: &str, text: &str) -> Result<(), Uncaught> {
    makedirs(&absolute_dirname(out)?)?;
    write_file(out, text)
}

/// The default mode, in translate.py's order of reads, checks and writes;
/// returns what it prints.
fn run_translate(args: &Args) -> TranslateResult<String> {
    let rom_path = value(args, "--rom", "rom/ristar.md");
    let db = value(args, "--db", "db/z80");
    let out = value(args, "--out", "build/z80");
    let gen_dir = value(args, "--gen", "build/gen/z80");

    let image_path = path_join(db, "image.txt");
    let line = parse_image_txt(&read_db_text(&image_path)?, &image_path)?;
    let rom = fs::read(rom_path).map_err(|error| os_error(&error, rom_path))?;
    let image = extract_image(&rom, &line)?;
    let entries_path = path_join(db, "entries.txt");
    let entries = parse_entries(&read_db_text(&entries_path)?, &entries_path)?;
    let selfmod_path = path_join(db, "selfmod.txt");
    let ranges = parse_selfmod(&read_db_text(&selfmod_path)?, &selfmod_path)?;

    let base = i64::try_from(line.base()).map_err(|_| {
        Uncaught::new(
            "OverflowError",
            "image base does not fit in 64 bits".to_string(),
        )
    })?;
    let analysis = analyze(&image, base, &entries_as_addresses(&entries)?, None)?;
    validate_selfmod(&analysis, &ranges)?;
    let report = analysis.report();
    let mut printed = summary(&analysis, image.len(), entries.len());

    makedirs(out)?;
    let analysis_path = path_join(out, "analysis.txt");
    write_file(&analysis_path, &report)?;
    makedirs(gen_dir)?;
    let source = generate_driver(&analysis, &ranges, line.base())?;
    let driver_path = path_join(gen_dir, "z80_driver.c");
    write_file(&driver_path, &source)?;
    if !args.flag("--quiet") {
        printed.push_str(&format!("wrote {analysis_path}\nwrote {driver_path}\n"));
    }
    Ok(printed)
}

/// `--one`; returns what it prints.
fn run_one(args: &Args, one: &str) -> TranslateResult<String> {
    let data = parse_hex_bytes(one)?;
    let at = parse_int(value(args, "--at", "1000"), 16)?;
    let (text, insn_text) = generate_one(&data, at, value(args, "--name", "z80_one"))?;
    let out = value(args, "--out", "build/z80");
    if out.is_empty() {
        return Ok(text);
    }
    write_beside(out, &text)?;
    Ok(format!("wrote {out}: {insn_text}\n"))
}

/// `--coverage`; returns what it prints.
fn run_coverage(args: &Args) -> TranslateResult<String> {
    let coverage = generate_coverage()?;
    let out = value(args, "--out", "build/z80");
    let mut printed = String::new();
    if out.is_empty() {
        printed.push_str(coverage.text());
    } else {
        write_beside(out, coverage.text())?;
    }
    printed.push_str(&coverage_line(&coverage));
    Ok(printed)
}

/// The whole tool for the arguments after the program name.
fn run(argv: &[String]) -> Reply {
    let args = match PARSER.parse(argv) {
        Ok(args) => args,
        Err(exit) => {
            return Reply {
                stdout: exit.stdout().to_string(),
                stderr: exit.stderr().to_string(),
                code: exit.code(),
            };
        }
    };
    let result = if let Some(one) = args.value("--one") {
        run_one(&args, one)
    } else if args.flag("--coverage") {
        run_coverage(&args)
    } else {
        run_translate(&args)
    };
    match result {
        Ok(stdout) => Reply {
            stdout,
            ..Reply::default()
        },
        Err(TranslateError::Fail(message)) => Reply {
            stdout: format!("FAIL: z80-translate {message}\n"),
            stderr: String::new(),
            code: 1,
        },
        Err(TranslateError::Uncaught(uncaught)) => Reply {
            stdout: String::new(),
            stderr: uncaught.traceback(),
            code: 1,
        },
    }
}

fn main() -> anyhow::Result<ExitCode> {
    let argv: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let reply = run(&argv);
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(reply.stdout.as_bytes())
        .and_then(|()| stdout.flush())
        .context("cannot write to stdout")?;
    io::stderr()
        .write_all(reply.stderr.as_bytes())
        .context("cannot write to stderr")?;
    Ok(ExitCode::from(reply.code))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn argv(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn dirname_of_absolute_paths() {
        // Arrange
        let paths = ["/a/b/../c/d.c", "/x", "one.c"];

        // Act
        let dirs: Vec<String> = paths
            .iter()
            .map(|path| absolute_dirname(path).unwrap())
            .collect();

        // Assert
        assert_eq!(dirs[0], "/a/c");
        assert_eq!(dirs[1], "/");
        assert!(Path::new(&dirs[2]).is_absolute());
    }

    #[test]
    fn one_with_an_empty_out_prints_the_source() {
        // Arrange
        let args = argv(&["--one", "00", "--out", ""]);

        // Act
        let reply = run(&args);

        // Assert
        assert_eq!(reply.code, 0);
        assert!(
            reply
                .stdout
                .starts_with("/* generated by tools/z80/translate.py --one; do not edit */\n")
        );
        assert!(reply.stdout.contains("void z80_one(struct z80 *z)\n"));
        assert!(reply.stderr.is_empty());
    }

    #[test]
    fn caught_errors_print_a_fail_line() {
        // Arrange
        let args = argv(&["--one", "zz", "--out", ""]);

        // Act
        let reply = run(&args);

        // Assert
        assert_eq!(
            reply,
            Reply {
                stdout: "FAIL: z80-translate --one needs hex bytes, got 'zz'\n".to_string(),
                stderr: String::new(),
                code: 1,
            }
        );
    }

    #[test]
    fn uncaught_errors_print_a_traceback() {
        // Arrange
        let args = argv(&["--one", "00", "--at", "xyz", "--out", ""]);

        // Act
        let reply = run(&args);

        // Assert
        assert_eq!(reply.code, 1);
        assert!(reply.stdout.is_empty());
        assert!(
            reply
                .stderr
                .starts_with("Traceback (most recent call last):\n")
        );
        assert!(
            reply
                .stderr
                .ends_with("ValueError: invalid literal for int() with base 16: 'xyz'\n")
        );
    }

    #[test]
    fn usage_errors_exit_two() {
        // Arrange
        let args = argv(&["--bogus"]);

        // Act
        let reply = run(&args);

        // Assert
        assert_eq!(reply.code, 2);
        assert_eq!(
            reply.stderr,
            format!("{USAGE}tools/z80/translate.py: error: unrecognized arguments: --bogus\n")
        );
    }
}
