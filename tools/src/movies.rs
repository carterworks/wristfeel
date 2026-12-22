//! Replays the movies: the exact build must match tests/movies.sha256, and the hand-written functions must
//! match the original code, in picture, memory, registers and sound of every frame.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail, ensure};
use sha2::{Digest, Sha256};

use crate::parallel;

const GOLDEN: &str = "tests/movies.sha256";
const QUICK_FRAMES: u32 = 9000;
const EXACT: &str = "ristar-headless";
const DECOMP: &str = "ristar-decomp-headless";
const REFERENCE: &str = "ristar-reference";

struct Movie {
    name: String,
    path: PathBuf,
    frames: u32,
}

/// What a build made of a movie: one digest of its frame hashes and its sound, and the hashes.
struct Replay {
    digest: String,
    hashes: String,
}

fn find(directory: &Path, found: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            find(&path, found)?;
        } else if path.extension().is_some_and(|extension| extension == "txt") {
            found.push(path);
        }
    }
    Ok(())
}

fn longest_first() -> Result<Vec<Movie>> {
    let root = Path::new("movies").canonicalize()?;
    let mut paths = Vec::new();
    find(&root, &mut paths)?;
    paths.sort();
    let mut movies = Vec::new();
    for path in paths {
        let text = fs::read_to_string(&path)?;
        let frames = text
            .lines()
            .find_map(|line| line.strip_prefix("# frames:"))
            .with_context(|| format!("{}: no '# frames: N' line", path.display()))?;
        movies.push(Movie {
            name: path
                .strip_prefix(&root)?
                .with_extension("")
                .display()
                .to_string(),
            frames: frames.trim().parse()?,
            path,
        });
    }
    movies.sort_by_key(|movie| Reverse(movie.frames));
    Ok(movies)
}

fn replay(binary: &str, movie: &Movie) -> Result<Replay> {
    let build = Path::new("build").canonicalize()?;
    let out = build.join("movies").join(binary).join(&movie.name);
    fs::create_dir_all(&out)?;
    let wav = out.join("sound.wav");
    let result = Command::new(build.join(binary))
        .arg("--rom")
        .arg(Path::new("rom/ristar.md").canonicalize()?)
        .arg("--movie")
        .arg(&movie.path)
        .args(["--frames", &movie.frames.to_string()])
        .arg("--out")
        .arg(&out)
        .arg("--wav")
        .arg(&wav)
        .current_dir(&out)
        .output()?;
    let errors = String::from_utf8_lossy(&result.stderr);
    ensure!(
        result.status.success(),
        "{binary}: {}: {errors}",
        result.status
    );
    let hashes = fs::read_to_string(out.join("hashes.txt"))?;
    let digest = Sha256::new()
        .chain_update(fs::read(&wav)?)
        .chain_update(&hashes);
    fs::remove_file(wav)?;
    Ok(Replay {
        digest: format!("{:x}", digest.finalize()),
        hashes,
    })
}

fn first_difference(left: &str, right: &str) -> String {
    let columns = left
        .lines()
        .next()
        .unwrap_or_default()
        .trim_start_matches(['#', ' ']);
    let mut frames = left.lines().zip(right.lines()).skip(1);
    if let Some((a, b)) = frames.find(|(a, b)| a != b) {
        let fields = columns
            .split_whitespace()
            .zip(a.split_whitespace().zip(b.split_whitespace()));
        let differing = fields.filter(|(_, (a, b))| a != b).map(|(name, _)| name);
        let differing: Vec<&str> = differing.collect();
        let frame = a.split_whitespace().next().unwrap_or_default();
        return format!("from frame {frame} in {}", differing.join(", "));
    }
    let same_length = left.lines().count() == right.lines().count();
    if same_length {
        "in sound only"
    } else {
        "in frame count"
    }
    .to_string()
}

fn finished(replay: &Result<Replay>) -> Result<&Replay> {
    replay.as_ref().map_err(|problem| anyhow!("{problem:#}"))
}

fn compare(
    movie: &Movie,
    golden: &HashMap<&str, &str>,
    [exact, decomp, reference]: &[Result<Replay>; 3],
) -> Result<()> {
    let exact = finished(exact)?;
    ensure!(
        golden.get(movie.name.as_str()) == Some(&exact.digest.as_str()),
        "the exact build differs from {GOLDEN}"
    );
    let decomp = finished(decomp)?;
    let reference = finished(reference)?;
    ensure!(
        decomp.digest == reference.digest,
        "hand-written code differs from the original {}",
        first_difference(&reference.hashes, &decomp.hashes)
    );
    Ok(())
}

pub fn check(all: bool) -> Result<()> {
    let mut movies = longest_first()?;
    movies.retain(|movie| all || (!movie.name.contains('/') && movie.frames <= QUICK_FRAMES));
    let text = fs::read_to_string(GOLDEN)?;
    let golden = text
        .lines()
        .filter_map(|line| line.split_once("  "))
        .map(|(digest, name)| (name, digest));
    let golden = golden.collect();
    let mut failures = 0;
    let builds: Vec<(&str, &Movie)> = movies
        .iter()
        .flat_map(|movie| [EXACT, DECOMP, REFERENCE].map(|binary| (binary, movie)))
        .collect();
    let replays = parallel::map(&builds, parallel::jobs(), |(binary, movie)| {
        replay(binary, movie)
    });
    let (by_movie, _) = replays.as_chunks::<3>();
    for (movie, replays) in movies.iter().zip(by_movie) {
        if let Err(problem) = compare(movie, &golden, replays) {
            failures += 1;
            println!("{}: {problem:#}", movie.name);
        }
    }
    if failures > 0 || movies.is_empty() {
        bail!("FAIL: movies, {failures} of {}", movies.len());
    }
    let frames: u32 = movies.iter().map(|movie| movie.frames).sum();
    println!("PASS: movies, {} movies, {frames} frames", movies.len());
    Ok(())
}

pub fn record() -> Result<()> {
    let movies = longest_first()?;
    let replays = parallel::map(&movies, parallel::jobs(), |movie| replay(EXACT, movie));
    let mut lines = Vec::new();
    for (movie, replay) in movies.iter().zip(replays) {
        lines.push((&movie.name, format!("{}  {}\n", replay?.digest, movie.name)));
    }
    lines.sort();
    fs::write(
        GOLDEN,
        lines.into_iter().map(|(_, line)| line).collect::<String>(),
    )?;
    Ok(())
}
