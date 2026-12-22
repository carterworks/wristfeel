//! Adds the jump target a trap report names to db/indirect.txt, and keeps its inputs as a movie.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;

const FRAMES_AFTER_TRAP: u32 = 300;
const DATABASE: &str = "db/indirect.txt";

pub fn run(report: &Path) -> Result<()> {
    let report = fs::read_to_string(report).with_context(|| report.display().to_string())?;
    let field = |name: &str| {
        let value = report
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(": "));
        value.with_context(|| format!("the report has no '{name}'"))
    };
    let trap = field("trap")?;
    let unknown = Regex::new(r"UNKNOWN TARGET ([0-9A-F]{6}) from ([0-9A-F]{6}) kind ([cjv])$")?;
    let Some((_, [target, site, kind])) = unknown.captures(trap).map(|found| found.extract())
    else {
        bail!("no database line can fix this trap: {trap}");
    };
    let edge = format!("{kind} {site} {target}");
    let text = fs::read_to_string(DATABASE)?;
    let mut edges: Vec<&str> = text.lines().collect();
    ensure!(
        !edges.contains(&edge.as_str()),
        "{edge} is already in {DATABASE}: rebuild"
    );
    edges.push(&edge);
    edges.sort_by_key(|line| {
        let mut fields: Vec<&str> = line.split_whitespace().collect();
        fields.rotate_left(1);
        fields
    });
    fs::write(DATABASE, edges.join("\n") + "\n")?;
    println!("added to {DATABASE}: {edge}");
    println!("other entries of the table read at {site} are probably missing too");

    let Ok(session) = fs::read_to_string(field("session")?) else {
        return Ok(());
    };
    let last_frame = field("frame")?.parse::<u32>()? + FRAMES_AFTER_TRAP;
    let mut movie = format!("# frames: {}\n", last_frame + 1);
    for line in session.lines() {
        let frame = line
            .split_whitespace()
            .next()
            .and_then(|frame| frame.parse::<u32>().ok());
        if frame.is_some_and(|frame| frame <= last_frame) {
            movie += line;
            movie.push('\n');
        }
    }
    let path = format!("movies/trap_{site}_{target}.txt");
    fs::write(&path, movie)?;
    println!("wrote {path}; when it plays without a trap: ./dev movies-record");
    Ok(())
}
