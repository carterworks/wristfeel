//! `ristar-wasm-emit`: compiles a directory of generated C into an Emscripten side module.
//!
//! ```text
//! ristar-wasm-emit --gen build/gen --include src/platform --out side.wasm
//!     [--exclude gen_cycles.c]... [--unit build/gen/z80/z80_driver.c]...
//!     [--export NAME]... [--validate] [--threads N]
//! ```
//!
//! The units are every `*.c` file of the gen directory in name order except the
//! `--exclude`d names, then each `--unit` file; the headers are the `*.h` files of the gen
//! and include directories. The module exports the `--export` names, by default
//! [`wasm_emit::PLATFORM_EXPORTS`]. `--threads` defaults to `RAYON_NUM_THREADS`, else 4.
//! On success it prints one line with the module size, the number of units and the time
//! taken.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use wasm_emit::{GeneratedC, PLATFORM_EXPORTS, emit_side_module, validate_side_module};

const DEFAULT_THREADS: usize = 4;
const USAGE: &str = "usage: --gen DIR --include DIR --out FILE [--exclude NAME]... [--unit FILE]... \
                     [--export NAME]... [--validate] [--threads N]";

struct Options {
    gen_dir: PathBuf,
    include_dir: PathBuf,
    out: PathBuf,
    exclude: Vec<String>,
    extra_units: Vec<PathBuf>,
    exports: Vec<String>,
    validate: bool,
    threads: usize,
}

fn parse_options(args: impl Iterator<Item = String>) -> Result<Options> {
    let mut gen_dir = None;
    let mut include_dir = None;
    let mut out = None;
    let mut exclude = Vec::new();
    let mut extra_units = Vec::new();
    let mut exports = Vec::new();
    let mut validate = false;
    let mut threads = None;
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().with_context(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--gen" => gen_dir = Some(PathBuf::from(value("--gen")?)),
            "--include" => include_dir = Some(PathBuf::from(value("--include")?)),
            "--out" => out = Some(PathBuf::from(value("--out")?)),
            "--exclude" => exclude.push(value("--exclude")?),
            "--unit" => extra_units.push(PathBuf::from(value("--unit")?)),
            "--export" => exports.push(value("--export")?),
            "--threads" => {
                threads = Some(
                    value("--threads")?
                        .parse()
                        .context("--threads needs a number")?,
                )
            }
            "--validate" => validate = true,
            other => bail!("unknown argument {other:?}; {USAGE}"),
        }
    }
    let threads = match threads {
        Some(threads) => threads,
        None => std::env::var("RAYON_NUM_THREADS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_THREADS),
    };
    Ok(Options {
        gen_dir: gen_dir.context("--gen is required")?,
        include_dir: include_dir.context("--include is required")?,
        out: out.context("--out is required")?,
        exclude,
        extra_units,
        exports: if exports.is_empty() {
            PLATFORM_EXPORTS.iter().map(|e| e.to_string()).collect()
        } else {
            exports
        },
        validate,
        threads: threads.max(1),
    })
}

fn files_with_extension(dir: &Path, extension: &str) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()
        .with_context(|| format!("listing {}", dir.display()))?;
    files.retain(|path| path.is_file() && path.extension().is_some_and(|e| e == extension));
    files.sort();
    Ok(files)
}

fn file_name(path: &Path) -> Result<String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_owned)
        .with_context(|| format!("{} has no UTF-8 file name", path.display()))
}

fn read_sources(options: &Options) -> Result<GeneratedC> {
    let mut sources = GeneratedC::new();
    for dir in [&options.include_dir, &options.gen_dir] {
        for path in files_with_extension(dir, "h")? {
            let text =
                fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
            sources.add_header(file_name(&path)?, text);
        }
    }
    let mut units = files_with_extension(&options.gen_dir, "c")?;
    for name in &options.exclude {
        let before = units.len();
        units.retain(|path| path.file_name().and_then(|n| n.to_str()) != Some(name.as_str()));
        if units.len() == before {
            bail!(
                "--exclude {name}: no such unit in {}",
                options.gen_dir.display()
            );
        }
    }
    units.extend(options.extra_units.iter().cloned());
    if units.is_empty() {
        bail!("{} has no .c files", options.gen_dir.display());
    }
    for name in &options.exports {
        sources.add_export(name.clone());
    }
    for path in units {
        let text =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        sources.add_unit(file_name(&path)?, text);
    }
    Ok(sources)
}

fn main() -> Result<()> {
    let options = parse_options(std::env::args().skip(1))?;
    let sources = read_sources(&options)?;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(options.threads)
        .build()
        .context("starting the thread pool")?;
    let started = Instant::now();
    let module = pool.install(|| emit_side_module(&sources))?;
    let emit_seconds = started.elapsed().as_secs_f64();
    if options.validate {
        validate_side_module(&module)?;
    }
    fs::write(&options.out, &module)
        .with_context(|| format!("writing {}", options.out.display()))?;
    println!(
        "wrote {} bytes: units={} threads={} emit_seconds={emit_seconds:.3}{}",
        module.len(),
        sources.units().len(),
        options.threads,
        if options.validate { " valid=yes" } else { "" }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(args: &[&str]) -> Result<Options> {
        parse_options(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_all_options() {
        let parsed = options(&[
            "--gen",
            "g",
            "--include",
            "i",
            "--out",
            "o.wasm",
            "--validate",
            "--threads",
            "2",
            "--exclude",
            "gen_cycles.c",
            "--unit",
            "z.c",
            "--export",
            "a",
            "--export",
            "b",
        ])
        .unwrap();

        assert_eq!(parsed.gen_dir, PathBuf::from("g"));
        assert_eq!(parsed.include_dir, PathBuf::from("i"));
        assert_eq!(parsed.out, PathBuf::from("o.wasm"));
        assert!(parsed.validate);
        assert_eq!(parsed.threads, 2);
        assert_eq!(parsed.exclude, ["gen_cycles.c"]);
        assert_eq!(parsed.extra_units, [PathBuf::from("z.c")]);
        assert_eq!(parsed.exports, ["a", "b"]);
    }

    #[test]
    fn exports_default_to_the_platform_symbols() {
        let parsed = options(&["--gen", "g", "--include", "i", "--out", "o"]).unwrap();

        assert_eq!(parsed.exports, PLATFORM_EXPORTS);
        assert!(parsed.exclude.is_empty() && parsed.extra_units.is_empty());
    }

    #[test]
    fn rejects_missing_and_unknown_options() {
        assert!(options(&["--gen", "g"]).is_err());
        assert!(options(&["--bogus"]).is_err());
        assert!(options(&["--threads", "x"]).is_err());
        assert!(options(&["--out"]).is_err());
    }
}
