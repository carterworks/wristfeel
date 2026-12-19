//! tools/ramcode.py in Rust: the same command line, files, output and exit
//! codes.  This file does the file system and process work; the decompressor
//! is the ramcode library.

use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use anyhow::Context;
use ramcode::{
    Block, RamCodeError, block_named, compare_reference, decompress_block, extract_line,
    output_path, read_blocks,
};
use z80::cli::{Args, Exit, OptSpec, Parser, os_error, unicode_decode_error};
use z80::pycompat::Uncaught;

const USAGE: &str = "usage: ramcode.py [-h] --rom ROM --list LIST [--out-dir OUT_DIR]
                  [--check-against CHECK_AGAINST] [--name NAME]
";

const HELP: &str = "usage: ramcode.py [-h] --rom ROM --list LIST [--out-dir OUT_DIR]
                  [--check-against CHECK_AGAINST] [--name NAME]

extract the code blocks the game decompresses to RAM

options:
  -h, --help            show this help message and exit
  --rom ROM
  --list LIST
  --out-dir OUT_DIR
  --check-against CHECK_AGAINST
  --name NAME
";

const PARSER: Parser = Parser::new(
    "ramcode.py",
    USAGE,
    HELP,
    &[
        OptSpec::required("--rom"),
        OptSpec::required("--list"),
        OptSpec::value("--out-dir"),
        OptSpec::value("--check-against"),
        OptSpec::value("--name"),
    ],
);

/// How ramcode.py's `main` ends besides returning a code.
#[derive(Debug)]
enum Failure {
    Caught(String),
    Uncaught(Uncaught),
    Usage(Exit),
}

impl From<RamCodeError> for Failure {
    fn from(error: RamCodeError) -> Failure {
        match error {
            RamCodeError::Error(message) => Failure::Caught(message),
            RamCodeError::Uncaught(uncaught) => Failure::Uncaught(uncaught),
        }
    }
}

/// What the process prints and the code it exits with.
#[derive(Debug, Default, PartialEq, Eq)]
struct Reply {
    stdout: String,
    stderr: String,
    code: u8,
}

fn os_failure(error: &io::Error, path: &str) -> Failure {
    Failure::Caught(os_error(error, path).message().to_string())
}

fn read_list(path: &str) -> Result<Vec<Block>, Failure> {
    let data = fs::read(path).map_err(|error| os_failure(&error, path))?;
    let text = match String::from_utf8(data) {
        Ok(text) => text,
        Err(error) => {
            return Err(Failure::Uncaught(unicode_decode_error(
                error.as_bytes(),
                &error.utf8_error(),
            )));
        }
    };
    Ok(read_blocks(&text, path)?)
}

/// Writes every block into `out_dir`, appending a line to `printed` for each
/// as ramcode.py prints them, so the lines before a failure still appear.
fn extract(
    rom: &[u8],
    blocks: &[Block],
    out_dir: &str,
    printed: &mut String,
) -> Result<u8, Failure> {
    fs::create_dir_all(out_dir).map_err(|error| os_failure(&error, out_dir))?;
    for block in blocks {
        let (data, consumed) = decompress_block(rom, block)?;
        let path = output_path(out_dir, block);
        fs::write(&path, &data).map_err(|error| os_failure(&error, &path))?;
        printed.push_str(&extract_line(block, &data, consumed, &path));
    }
    Ok(0)
}

fn check(
    rom: &[u8],
    block: &Block,
    reference_path: &str,
    printed: &mut String,
) -> Result<u8, Failure> {
    let (data, _) = decompress_block(rom, block)?;
    let reference = fs::read(reference_path).map_err(|error| os_failure(&error, reference_path))?;
    let (line, code) = compare_reference(block, &data, &reference);
    printed.push_str(&line);
    Ok(code)
}

fn run_args(args: &Args, printed: &mut String) -> Result<u8, Failure> {
    let present = |name: &str| args.value(name).filter(|value| !value.is_empty());
    let check_against = present("--check-against");
    let name = present("--name");
    let out_dir = present("--out-dir");
    if check_against.is_some() && name.is_none() {
        return Err(Failure::Usage(PARSER.error("--check-against needs --name")));
    }
    if name.is_some() && check_against.is_none() {
        return Err(Failure::Usage(PARSER.error("--name needs --check-against")));
    }
    if out_dir.is_some() && check_against.is_some() {
        return Err(Failure::Usage(
            PARSER.error("--out-dir and --check-against are exclusive"),
        ));
    }
    let rom_path = args.value("--rom").unwrap_or_default();
    let rom = fs::read(rom_path).map_err(|error| os_failure(&error, rom_path))?;
    let blocks = read_list(args.value("--list").unwrap_or_default())?;
    if let (Some(reference), Some(name)) = (check_against, name) {
        let block = block_named(&blocks, name)?;
        return check(&rom, block, reference, printed);
    }
    if let Some(out_dir) = out_dir {
        return extract(&rom, &blocks, out_dir, printed);
    }
    Err(Failure::Usage(
        PARSER.error("one of --out-dir or --check-against is required"),
    ))
}

fn usage_reply(exit: &Exit, printed: String) -> Reply {
    Reply {
        stdout: printed + exit.stdout(),
        stderr: exit.stderr().to_string(),
        code: exit.code(),
    }
}

/// The whole tool for the arguments after the program name.
fn run(argv: &[String]) -> Reply {
    let args = match PARSER.parse(argv) {
        Ok(args) => args,
        Err(exit) => return usage_reply(&exit, String::new()),
    };
    let mut printed = String::new();
    match run_args(&args, &mut printed) {
        Ok(code) => Reply {
            stdout: printed,
            stderr: String::new(),
            code,
        },
        Err(Failure::Caught(message)) => Reply {
            stdout: printed,
            stderr: format!("ramcode: error: {message}\n"),
            code: 1,
        },
        Err(Failure::Uncaught(uncaught)) => Reply {
            stdout: printed,
            stderr: uncaught.traceback(),
            code: 1,
        },
        Err(Failure::Usage(exit)) => usage_reply(&exit, printed),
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
    use super::*;

    fn argv(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn missing_required_options_are_usage_errors() {
        // Arrange
        let args = argv(&[]);

        // Act
        let reply = run(&args);

        // Assert
        assert_eq!(reply.code, 2);
        assert_eq!(
            reply.stderr,
            format!(
                "{USAGE}ramcode.py: error: the following arguments are required: --rom, --list\n"
            )
        );
    }

    #[test]
    fn name_without_check_against_is_refused_before_reading() {
        // Arrange
        let args = argv(&["--rom", "r", "--list", "l", "--name", "n"]);

        // Act
        let reply = run(&args);

        // Assert
        assert_eq!(reply.code, 2);
        assert!(
            reply
                .stderr
                .ends_with("ramcode.py: error: --name needs --check-against\n")
        );
    }

    #[test]
    fn help_goes_to_stdout() {
        // Arrange
        let args = argv(&["-h"]);

        // Act
        let reply = run(&args);

        // Assert
        assert_eq!(
            reply,
            Reply {
                stdout: HELP.to_string(),
                stderr: String::new(),
                code: 0,
            }
        );
    }
}
