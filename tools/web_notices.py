#!/usr/bin/env python3
"""Print the licence notices of the third-party code inside build/site.

The crates are the ones cargo links into the translator, so a new dependency brings its
notice with it, and a crate or library without a licence file stops the build.

Usage: python3 tools/web_notices.py --emscripten-root DIR --crates-manifest Cargo.toml
"""

import argparse
import json
import subprocess
import sys
from pathlib import Path

TARGET = "wasm32-unknown-unknown"
EMSCRIPTEN_PARTS = [
    ("Emscripten runtime and JavaScript glue", "LICENSE"),
    ("musl libc", "system/lib/libc/musl/COPYRIGHT"),
    ("LLVM compiler-rt", "system/lib/compiler-rt/LICENSE.TXT"),
]
INTRODUCTION = """\
The page contains compiled code of the open-source components below. Their licences
apply to those components only.
"""
# rustc's package does not install the texts; the Apache one is printed for the crates.
RUST_STANDARD_LIBRARY = """\
Copyright (c) The Rust Project Contributors
Used under the Apache License, Version 2.0, whose text is printed below with the crates.
"""


def cargo_metadata(manifest: Path) -> dict:
    command = [
        "cargo",
        "metadata",
        "--locked",
        "--format-version",
        "1",
        "--filter-platform",
        TARGET,
        "--manifest-path",
        str(manifest),
    ]
    return json.loads(subprocess.run(command, check=True, stdout=subprocess.PIPE, text=True).stdout)


def linked_packages(metadata: dict, root_name: str) -> list[dict]:
    """The registry packages compiled for root_name, without build and test dependencies."""
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    pending = [key for key, package in packages.items() if package["name"] == root_name]
    seen = set(pending)
    while pending:
        for dependency in nodes[pending.pop()]["deps"]:
            is_linked = any(kind["kind"] is None for kind in dependency["dep_kinds"])
            if is_linked and dependency["pkg"] not in seen:
                seen.add(dependency["pkg"])
                pending.append(dependency["pkg"])
    return sorted(
        (packages[key] for key in seen if packages[key]["source"]),
        key=lambda package: (package["name"], package["version"]),
    )


def licence_files(package: dict) -> list[Path]:
    directory = Path(package["manifest_path"]).parent
    return sorted(
        path
        for path in directory.iterdir()
        if path.is_file() and path.name.upper().startswith(("LICENSE", "COPYING", "NOTICE"))
    )


def notices(emscripten_root: Path, manifest: Path) -> list[tuple[str, str]]:
    sections = [(title, (emscripten_root / name).read_text()) for title, name in EMSCRIPTEN_PARTS]
    sections.append(("Rust standard library", RUST_STANDARD_LIBRARY))
    titles_by_text: dict[str, list[str]] = {}
    for package in linked_packages(cargo_metadata(manifest), "ristar-translator"):
        title = "%s %s (%s)" % (package["name"], package["version"], package["license"])
        files = licence_files(package)
        if not files:
            raise SystemExit("error: %s has no licence file" % title)
        for path in files:
            titles_by_text.setdefault(path.read_text().strip(), []).append(title)
    return sections + [("\n".join(titles), text) for text, titles in titles_by_text.items()]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--emscripten-root", type=Path, required=True)
    parser.add_argument("--crates-manifest", type=Path, required=True)
    arguments = parser.parse_args()
    rule = "=" * 78
    print(INTRODUCTION)
    for title, text in notices(arguments.emscripten_root, arguments.crates_manifest):
        print("%s\n%s\n%s\n\n%s\n" % (rule, title, rule, text.strip()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
