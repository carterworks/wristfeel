#!/usr/bin/env python3
"""Control that the seeded picture sample draws only from windows past the union
of the nine core part files, and that its plan line says so."""

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WINDOW = 600


def read_core(path):
    prefix = {}
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        text = line.split("#", 1)[0].strip()
        if not text:
            continue
        movie, config, frames = text.split()
        prefix[(movie, config)] = max(prefix.get((movie, config), 0), int(frames))
    return prefix


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--work", default=None)
    parser.add_argument("--seeds", type=int, default=5)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    work = Path(args.work) if args.work else root / "build" / "work" / "b4" / "control-sample"
    tree = work / "tree"
    shutil.rmtree(work, ignore_errors=True)
    (tree / "tools").mkdir(parents=True)
    shutil.copy2(root / "tools" / "core_plan.py", tree / "tools" / "core_plan.py")
    shutil.copytree(root / "movies", tree / "movies")
    (tree / "tests" / "infra").mkdir(parents=True)
    (tree / "tests" / "ref_pictures").mkdir(parents=True)
    for name in ("equal_frames.txt", "core_strata.txt", "pinned.txt", "core_segments.txt"):
        shutil.copy2(root / "tests" / "infra" / name, tree / "tests" / "infra" / name)
    parts = []
    for path in sorted((root / "tests" / "infra").glob("core_segments_smoke_*.txt")):
        if path.name == "core_segments_smoke_sample.txt":
            continue
        parts.append(path.name)
        shutil.copy2(path, tree / "tests" / "infra" / path.name)
    sample_core = root / "tests" / "infra" / "core_segments_smoke_sample.txt"
    shutil.copy2(sample_core, tree / "tests" / "infra" / sample_core.name)
    for name in ("floors.txt", "floors_sound.txt"):
        shutil.copy2(root / "tests" / "ref_pictures" / name, tree / "tests" / "ref_pictures" / name)
    core_prefix = {}
    for name in parts:
        for key, frames in read_core(tree / "tests" / "infra" / name).items():
            core_prefix[key] = max(core_prefix.get(key, 0), frames)
    lengths = {}
    for path in (tree / "movies").glob("*.txt"):
        if path.name.endswith(".script.txt"):
            continue
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.startswith("# frames:"):
                lengths[path.stem] = int(line.split()[2])
    command = [sys.executable, "tools/core_plan.py", "plan",
               "--title", "check-ref-pictures-smoke-sample",
               "--core", "tests/infra/core_segments_smoke_sample.txt"]
    for name in parts:
        command += ["--outside-core", f"tests/infra/{name}"]
    failures = []
    sampled_total = 0
    for seed in range(1, args.seeds + 1):
        plan_path = work / f"plan-{seed}.txt"
        result = subprocess.run(command + ["--seed", str(seed), "--out", str(plan_path)],
                                cwd=tree, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        if result.returncode != 0:
            failures.append(f"seed {seed}: core_plan plan failed: {result.stderr.strip()}")
            break
        summary = result.stderr.strip().splitlines()[-1] if result.stderr.strip() else ""
        for phrase in ("outside the core", "core=0 segments"):
            if phrase not in summary:
                failures.append(f"seed {seed}: plan line lacks '{phrase}': {summary}")
        for line in plan_path.read_text(encoding="utf-8").splitlines():
            if not line.strip() or line.startswith("#"):
                continue
            code, _, comment = line.partition("#")
            fields = code.split()
            movie, config = fields[0], fields[1]
            for match in re.finditer(r"sample w(\d+)", comment):
                index = int(match.group(1))
                sampled_total += 1
                end = min((index + 1) * WINDOW, lengths.get(movie, 3000))
                if end <= core_prefix.get((movie, config), 0):
                    failures.append(f"seed {seed}: sampled window {movie} {config} w{index} "
                                    f"lies inside the core")
    if sampled_total == 0 and not failures:
        failures.append("no sampled window was drawn")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print(f"PASS: control-sample seeds={args.seeds} sampled_windows={sampled_total} inside_core=0")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
