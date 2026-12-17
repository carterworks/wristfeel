#!/usr/bin/env python3
"""Control for the stamp input lists: every check-ref-pictures-smoke-* line left
in check_inputs.txt covers files under src/, movies/, oracle/ and
tests/ref_pictures/; no random check is stamped; check-capture-cache-controls
covers src/ and oracle/; every check with an inputs line whose make recipe or
prerequisites mention the reference, a movie capture or the game binary covers
oracle/, movies/ or src/; and every transitive make prerequisite file of a
stamped check lies under one of its input paths."""

import argparse
import ast
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DATABASE_START = "# Implicit Rules"
DATABASE_END = "# files hash-table stats:"
TARGET = re.compile(r"^([^\s:#]+):{1,2}\s*(.*)$")
ASSIGNMENT = re.compile(r"^([A-Za-z_][A-Za-z0-9_.-]*)\s*(?::=|\+=|\?=|=)\s*(.*)$")
VARIABLE = re.compile(r"\$\(([A-Za-z_][A-Za-z0-9_.-]*)\)|\$\{([A-Za-z_][A-Za-z0-9_.-]*)\}")
SCRIPT_TOKEN = re.compile(r"[A-Za-z0-9_./+-]+")


def expand(text, values, depth=0):
    if depth > 12:
        return text

    def replace(match):
        name = match.group(1) or match.group(2)
        if name not in values:
            return match.group(0)
        return expand(values[name], values, depth + 1)

    return VARIABLE.sub(replace, text)


def pattern_stem(pattern, name):
    if "%" not in pattern:
        return None
    expression = "^" + ".*".join(re.escape(part) for part in pattern.split("%")) + "$"
    match = re.match(expression, name)
    if not match:
        return None
    return match.group(1) if match.groups() else ""


def make_database(root, checks):
    result = subprocess.run([str(root / "dev"), "--", "make", "-pn", *checks], cwd=root,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    lines = result.stdout.splitlines()
    try:
        start = lines.index(DATABASE_START) + 1
        end = lines.index(DATABASE_END)
    except ValueError:
        detail = (result.stderr.strip() or result.stdout.strip())[-400:]
        return None, f"make -pn printed no rule database with exit {result.returncode}: {detail}"
    values = {}
    for line in lines:
        match = ASSIGNMENT.match(line)
        if match:
            values[match.group(1)] = match.group(2)
    rules = {}
    patterns = {}
    current = None
    for line in lines[start:end]:
        if line.startswith("\t"):
            if current is not None:
                current["recipes"].append(expand(line[1:], values))
            continue
        if line.startswith("#") or not line.strip():
            continue
        match = TARGET.match(line)
        if not match:
            current = None
            continue
        name, prerequisite_text = match.groups()
        table = patterns if "%" in name else rules
        entry = table.setdefault(name, {"prerequisites": [], "recipes": []})
        for token in prerequisite_text.replace("|", " ").split():
            entry["prerequisites"].extend(expand(token, values).split())
        current = entry
    return (rules, patterns), None


def reachable(target, rules, patterns):
    seen = set()
    stack = [target]
    names = []
    recipes = []
    while stack:
        name = stack.pop()
        if name in seen:
            continue
        seen.add(name)
        names.append(name)
        entry = rules.get(name)
        if entry:
            recipes.extend(entry["recipes"])
            stack.extend(entry["prerequisites"])
        for pattern, pattern_entry in patterns.items():
            stem = pattern_stem(pattern, name)
            if stem is None:
                continue
            recipes.extend(pattern_entry["recipes"])
            stack.extend(prerequisite.replace("%", stem)
                         for prerequisite in pattern_entry["prerequisites"])
    return names, recipes


def direct_recipes(name, rules, patterns):
    recipes = list(rules.get(name, {}).get("recipes", []))
    for pattern, entry in patterns.items():
        if pattern_stem(pattern, name) is not None:
            recipes.extend(entry["recipes"])
    return recipes


def prerequisites_of(name, rules, patterns):
    prerequisites = list(rules.get(name, {}).get("prerequisites", []))
    for pattern, entry in patterns.items():
        stem = pattern_stem(pattern, name)
        if stem is not None:
            prerequisites.extend(prerequisite.replace("%", stem)
                                 for prerequisite in entry["prerequisites"])
    return prerequisites


def dependency_files(target, rules, patterns, root):
    leaves = set()
    seen = set()
    stack = [target]
    while stack:
        name = stack.pop()
        if name in seen:
            continue
        seen.add(name)
        prerequisites = prerequisites_of(name, rules, patterns)
        if name.startswith("build/"):
            stack.extend(prerequisites)
            continue
        path = Path(os.path.normpath(root / name))
        try:
            relative = path.relative_to(root)
        except ValueError:
            continue
        if path.is_file():
            leaves.add(str(relative))
        else:
            stack.extend(prerequisites)
    return sorted(leaves)


def recipe_files(root, recipes):
    found = set()
    for line in recipes:
        for token in SCRIPT_TOKEN.findall(line):
            if token.startswith("-") or token.startswith("$"):
                continue
            path = Path(os.path.normpath(root / token))
            try:
                relative = path.relative_to(root)
            except ValueError:
                continue
            if not relative.parts or relative.parts[0] == "build":
                continue
            if path.is_file():
                found.add(str(relative))
    return sorted(found)


def script_source(path, text):
    if path.suffix == ".py":
        try:
            tree = ast.parse(text)
        except SyntaxError:
            tree = None
        if tree is not None:
            for node in ast.walk(tree):
                if isinstance(node, (ast.Module, ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                    body = node.body
                    if body and isinstance(body[0], ast.Expr) and isinstance(body[0].value, ast.Constant) \
                            and isinstance(body[0].value.value, str):
                        node.body = body[1:]
            return ast.unparse(tree)
    return "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("#"))


def script_texts(root, recipes):
    texts = []
    seen = set()
    for line in recipes:
        for token in SCRIPT_TOKEN.findall(line):
            path = Path(os.path.normpath(root / token))
            try:
                path.relative_to(root)
            except ValueError:
                continue
            if path in seen or path.suffix not in (".sh", ".py") or not path.is_file():
                continue
            seen.add(path)
            try:
                texts.append(script_source(path, path.read_text(encoding="utf-8", errors="replace")))
            except OSError:
                continue
    return texts


def validate(root, stamp_inputs, database=None):
    checks = {}
    for line in (root / "tests" / "infra" / "checks.txt").read_text(encoding="utf-8").splitlines():
        text = line.split("#", 1)[0].strip()
        if not text:
            continue
        fields = text.split()
        checks[fields[0]] = "random" in fields[5:]
    declared = stamp_inputs.declared(root / "tests" / "infra" / "check_inputs.txt")
    failures = []
    for name in sorted(declared):
        if name in checks and checks[name]:
            failures.append(f"random check {name} has a line in check_inputs.txt")
        if not name.startswith("check-ref-pictures-smoke-"):
            continue
        files, missing = stamp_inputs.expand(declared[name], root)
        relative = [str(path.relative_to(root)) for path in files]
        for directory in ("src/", "movies/", "oracle/", "tests/ref_pictures/"):
            if not any(path.startswith(directory) for path in relative):
                failures.append(f"{name} inputs cover no file under {directory}")
        if missing:
            failures.append(f"{name} has missing input patterns: {' '.join(missing)}")
    cache = declared.get("check-capture-cache-controls")
    if cache is None:
        failures.append("check-capture-cache-controls has no inputs line")
    else:
        files, missing = stamp_inputs.expand(cache, root)
        relative = [str(path.relative_to(root)) for path in files]
        for directory in ("src/", "oracle/"):
            if not any(path.startswith(directory) for path in relative):
                failures.append(f"check-capture-cache-controls inputs cover no file under {directory}")
        if missing:
            failures.append(f"check-capture-cache-controls has missing input patterns: {' '.join(missing)}")

    if database is None:
        database, error = make_database(root, list(declared))
    else:
        error = None
    if error:
        failures.append(error)
    else:
        rules, patterns = database
        for name in sorted(declared):
            names, recipes = reachable(name, rules, patterns)
            if name not in rules and not any(pattern_stem(pattern, name) is not None for pattern in patterns):
                failures.append(f"{name} has no make recipe")
                continue
            scripts = script_texts(root, direct_recipes(name, rules, patterns))
            mentions = "\n".join(names + recipes + scripts)
            required = []
            if any(token in mentions for token in ("oracle/", "refemu", "build/ref")):
                required.append("oracle/")
            if any(token in mentions for token in ("movies/", "capture.stamp", "build/ref")):
                required.append("movies/")
            if any(token in mentions for token in ("build/ristar", "ristar-headless",
                                                    "ristar-trace")):
                required.append("src/")
            for directory in required:
                covered = any(pattern.rstrip("/") == directory.rstrip("/")
                              for pattern in declared[name])
                if not covered:
                    failures.append(f"{name} make recipe or prerequisites mention "
                                    f"{directory.rstrip('/')} but its inputs do not cover {directory}")
            for relative in dependency_files(name, rules, patterns, root):
                if not stamp_inputs.covered(relative, declared[name]):
                    failures.append(f"{name} depends on {relative} but its inputs do not cover it")
            for relative in recipe_files(root, direct_recipes(name, rules, patterns)):
                if not stamp_inputs.covered(relative, declared[name]):
                    failures.append(f"{name} runs {relative} but its inputs do not cover it")
    return failures, declared, database


def make_scratch(source, dest):
    shutil.rmtree(dest, ignore_errors=True)
    dest.mkdir(parents=True)
    for item in sorted(source.iterdir()):
        if item.name in ("build", "local", ".git", "tests"):
            continue
        (dest / item.name).symlink_to(item, target_is_directory=item.is_dir())
    (dest / "tests").mkdir()
    for item in sorted((source / "tests").iterdir()):
        if item.name == "infra":
            continue
        (dest / "tests" / item.name).symlink_to(item, target_is_directory=item.is_dir())
    (dest / "tests" / "infra").mkdir()
    for item in sorted((source / "tests" / "infra").iterdir()):
        if item.name in ("check_inputs.txt", "checks.txt"):
            continue
        (dest / "tests" / "infra" / item.name).symlink_to(item, target_is_directory=item.is_dir())
    for name in ("check_inputs.txt", "checks.txt"):
        shutil.copy2(source / "tests" / "infra" / name, dest / "tests" / "infra" / name)


def scratch_without(source_inputs, target, removed, dest):
    lines = source_inputs.read_text(encoding="utf-8").splitlines()
    changed = False
    output = []
    for line in lines:
        if line.split()[:1] == [target]:
            fields = [token for token in line.split() if token not in removed]
            output.append(" ".join(fields))
            changed = True
        else:
            output.append(line)
    if not changed:
        raise RuntimeError(f"no inputs line for {target}")
    (dest / "tests" / "infra" / "check_inputs.txt").write_text("\n".join(output) + "\n",
                                                                encoding="utf-8")


def self_controls(root, work, stamp_inputs, database):
    failures = []
    scratch = work / "prereq-scratch"
    make_scratch(root, scratch)
    source_inputs = root / "tests" / "infra" / "check_inputs.txt"
    prereq_cases = (
        ("check-line-redraw", "src/platform/", "src/platform/"),
        ("check-vdp-render-control", "src/platform/", "src/platform/"),
        ("check-ref-pictures-smoke-menu",
         "tests/infra/core_segments_smoke_menu.txt",
         "tests/infra/core_segments_smoke_menu.txt"),
    )
    prereq_passed = 0
    for check, token, expected_prefix in prereq_cases:
        scratch_without(source_inputs, check, {token}, scratch)
        case_failures, _, _ = validate(scratch, stamp_inputs, database)
        pattern_start = f"{check} depends on {expected_prefix}"
        matched = any(failure.startswith(pattern_start) and
                      failure.endswith(" but its inputs do not cover it")
                      for failure in case_failures)
        if matched:
            prereq_passed += 1
        else:
            sample = "; ".join(case_failures[:3]) if case_failures else "no failure"
            failures.append(f"prereq control {check} without {token} was not refused: {sample}")
    recipe_cases = (
        ("check-hand-helpers", "tests/hand/", "tests/hand/check.py"),
        ("check-game-sound-control", "tests/game_sound/",
         "tests/game_sound/check_status_control.sh"),
    )
    recipe_passed = 0
    for check, token, expected_file in recipe_cases:
        scratch_without(source_inputs, check, {token}, scratch)
        case_failures, _, _ = validate(scratch, stamp_inputs, database)
        expected = f"{check} runs {expected_file} but its inputs do not cover it"
        if expected in case_failures:
            recipe_passed += 1
        else:
            sample = "; ".join(case_failures[:3]) if case_failures else "no failure"
            failures.append(f"recipe control {check} without {token} was not refused: {sample}")
    return failures, prereq_passed, recipe_passed


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--work", default=None)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    work = Path(args.work) if args.work else root / "build" / "work" / "control-inputs"
    sys.path.insert(0, str(root / "tools"))
    import stamp_inputs

    failures, declared, database = validate(root, stamp_inputs)
    control_failures, prereq_passed, recipe_passed = self_controls(root, work, stamp_inputs, database)
    failures.extend(control_failures)
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print(f"PASS: check-inputs smoke_lines={sum(1 for n in declared if n.startswith('check-ref-pictures-smoke-'))} "
          f"random_stamped=0 capture_cache=src,oracle make_rules={len(declared)} "
          f"prereq_controls={prereq_passed}/3 recipe_script_controls={recipe_passed}/2")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
