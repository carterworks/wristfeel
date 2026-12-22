//! Prints the licence notices of the third-party code inside build/site.
//!
//! The crates are the ones cargo links into the translator, so a new dependency brings its notice with it, and a
//! crate or library without a licence file stops the build.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};
use serde_json::Value;

const EMSCRIPTEN_PARTS: [(&str, &str); 3] = [
    ("Emscripten runtime and JavaScript glue", "LICENSE"),
    ("musl libc", "system/lib/libc/musl/COPYRIGHT"),
    ("LLVM compiler-rt", "system/lib/compiler-rt/LICENSE.TXT"),
];
const INTRODUCTION: &str = "\
The page contains compiled code of the open-source components below. Their licences
apply to those components only.
";
// rustc's package does not install the texts; the Apache one is printed for the crates.
const RUST_STANDARD_LIBRARY: &str = "\
Copyright (c) The Rust Project Contributors
Used under the Apache License, Version 2.0, whose text is printed below with the crates.
";

fn text<'a>(value: &'a Value, name: &str) -> Result<&'a str> {
    value[name]
        .as_str()
        .with_context(|| format!("cargo metadata has no {name}"))
}

fn list<'a>(value: &'a Value, name: &str) -> Result<&'a Vec<Value>> {
    value[name]
        .as_array()
        .with_context(|| format!("cargo metadata has no {name}"))
}

fn cargo_metadata() -> Result<Value> {
    let output = Command::new("cargo")
        .args(["metadata", "--locked", "--format-version", "1"])
        .args(["--filter-platform", "wasm32-unknown-unknown"])
        .args(["--manifest-path", "translator/Cargo.toml"])
        .output()?;
    ensure!(
        output.status.success(),
        "cargo metadata: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// The registry packages compiled for the translator, without build and test dependencies.
fn linked_packages(metadata: &Value) -> Result<Vec<&Value>> {
    let packages = list(metadata, "packages")?;
    let root = packages
        .iter()
        .find(|package| package["name"] == "ristar-translator");
    let mut pending = vec![text(root.context("no translator")?, "id")?];
    let mut seen: HashSet<&str> = pending.iter().copied().collect();
    let nodes = list(&metadata["resolve"], "nodes")?;
    while let Some(id) = pending.pop() {
        let node = nodes
            .iter()
            .find(|node| node["id"] == id)
            .context("a package without a node")?;
        for dependency in list(node, "deps")? {
            let is_linked = list(dependency, "dep_kinds")?
                .iter()
                .any(|kind| kind["kind"].is_null());
            let package = text(dependency, "pkg")?;
            if is_linked && seen.insert(package) {
                pending.push(package);
            }
        }
    }
    let linked = |package: &&Value| package["id"].as_str().is_some_and(|id| seen.contains(id));
    let mut linked: Vec<&Value> = packages
        .iter()
        .filter(linked)
        .filter(|package| !package["source"].is_null())
        .collect();
    linked.sort_by_key(|package| (package["name"].as_str(), package["version"].as_str()));
    Ok(linked)
}

fn licence_files(package: &Value) -> Result<BTreeSet<PathBuf>> {
    let manifest = Path::new(text(package, "manifest_path")?);
    let mut files = BTreeSet::new();
    for entry in fs::read_dir(
        manifest
            .parent()
            .context("a manifest without a directory")?,
    )? {
        let path = entry?.path();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_uppercase();
        if path.is_file()
            && ["LICENSE", "COPYING", "NOTICE"]
                .iter()
                .any(|start| name.starts_with(start))
        {
            files.insert(path);
        }
    }
    Ok(files)
}

pub fn run(emscripten_root: &Path) -> Result<()> {
    let mut sections = Vec::new();
    for (title, name) in EMSCRIPTEN_PARTS {
        sections.push((
            title.to_string(),
            fs::read_to_string(emscripten_root.join(name))?,
        ));
    }
    sections.push((
        "Rust standard library".to_string(),
        RUST_STANDARD_LIBRARY.to_string(),
    ));
    let mut order = Vec::new();
    let mut titles_by_text: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for package in linked_packages(&cargo_metadata()?)? {
        let (name, version) = (text(package, "name")?, text(package, "version")?);
        let title = format!("{name} {version} ({})", text(package, "license")?);
        let files = licence_files(package)?;
        ensure!(!files.is_empty(), "{title} has no licence file");
        for path in files {
            let licence = fs::read_to_string(path)?.trim().to_string();
            let titles = titles_by_text.entry(licence.clone()).or_default();
            if titles.is_empty() {
                order.push(licence);
            }
            titles.push(title.clone());
        }
    }
    sections.extend(
        order
            .into_iter()
            .map(|licence| (titles_by_text[&licence].join("\n"), licence)),
    );
    let rule = "=".repeat(78);
    println!("{INTRODUCTION}");
    for (title, licence) in sections {
        println!("{rule}\n{title}\n{rule}\n\n{}\n", licence.trim());
    }
    Ok(())
}
