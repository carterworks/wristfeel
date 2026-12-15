#!/usr/bin/env python3
import ast
import hashlib
import importlib.util
import marshal
import os
import random
import shutil
import signal
import struct
import subprocess
import sys
import time
from pathlib import Path
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[2]
TOOL = Path(
    os.environ.get("LANDING_GATE_TOOL", str(ROOT / "tools" / "landing_gate.py"))
).resolve()
REAL_RULES = ROOT / "tools" / "landing_rules"
WORK = ROOT / "build" / "work" / "landing-gate-selftest"


def throwaway_local(repo):
    root = Path(__file__).resolve().parents[2] / "build" / "work" / "landing-gate-selftest"
    resolved = Path(repo).resolve()
    if resolved == root or root not in resolved.parents:
        raise ValueError(f"not a throwaway repository under {root}: {resolved}")
    target = (resolved / "local").resolve()
    if target == root or root not in target.parents:
        raise ValueError(f"local resolves outside throwaway root {root}: {target}")
    return target


DEV_SCRIPT = """#!/bin/sh
case "${1:-}" in
  check-ok) echo "PASS: check-ok n=1" ;; check-bad) echo "FAIL: check-bad broken"; exit 1 ;; check-liar) echo "PASS: check-liar n=1"; exit 1 ;;
  check-two) echo "PASS: check-two n=2" ;; check-quiet) : ;; check-dirty) echo dirty >> hello.txt; echo "PASS: check-dirty n=1" ;;
  check-slow) sleep 30; echo "PASS: check-slow n=1" ;; check-bg) sleep 300.123 >/dev/null 2>&1 & echo "PASS: check-bg n=1" ;; check-makeflags) printf 'PASS: check-makeflags MAKEFLAGS=%s MFLAGS=%s MAKELEVEL=%s MAKEOVERRIDES=%s\n' "${MAKEFLAGS:-}" "${MFLAGS:-}" "${MAKELEVEL:-}" "${MAKEOVERRIDES:-}" ;; check-skip) if [ -n "${SKIPME:-}" ]; then echo "PASS: check-skip n=1"; else echo "FAIL: check-skip skipme-unset"; exit 1; fi ;; check-env) env; echo "PASS: check-env n=1" ;; *) echo "unknown target ${1:-}" >&2; exit 2 ;;
esac
"""
DEFAULT_CHECKS = (("check-ok", "^PASS: check-ok n=1$", 60),)

FAIL_REPOS = []


class CaseError(Exception):
    def __init__(self, expected, happened):
        super().__init__(expected, happened)
        self.expected = expected
        self.happened = happened


class CaseFailure(Exception):
    def __init__(self, number, expected, happened):
        super().__init__(number, expected, happened)
        self.number = number
        self.expected = expected
        self.happened = happened


def require(condition, expected, happened):
    if not condition:
        raise CaseError(expected, happened)


def clean_environment():
    env = os.environ.copy()
    for key in (
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_COMMON_DIR",
    ):
        env.pop(key, None)
    return env


def git(repo, *args, check=True):
    proc = subprocess.run(
        ["git", "-C", str(repo), *args],
        cwd=str(repo),
        env=clean_environment(),
        capture_output=True,
        text=True,
    )
    if check and proc.returncode != 0:
        raise RuntimeError(
            f"git {' '.join(args)} failed in {repo}: {proc.stderr.strip() or proc.stdout.strip()}"
        )
    return proc


def git_out(repo, *args):
    return git(repo, *args).stdout.strip()


def git_patch(repo, *args):
    return git(repo, *args).stdout


def sha256_file(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def init_repo(repo, branch=None):
    repo.mkdir(parents=True, exist_ok=True)
    git(repo, "init", "-q")
    if branch is not None:
        git(repo, "symbolic-ref", "HEAD", f"refs/heads/{branch}")
    git(repo, "config", "user.name", "selftest")
    git(repo, "config", "user.email", "selftest@example.invalid")


def fake_rom_bytes():
    rng = random.Random(20261214)
    return bytes(rng.randrange(256) for _ in range(65536))


def fake_rom_sha1():
    return hashlib.sha1(fake_rom_bytes()).hexdigest()


def fake_generated_c():
    lines = [
        "#include <stdint.h>",
        "static uint32_t gen_000_state;",
        "void gen_000_init(void) {",
    ]
    for index in range(1, 36):
        lines.append(f"    gen_000_state += {index}u;")
    lines.append("    gen_000_state ^= gen_000_state >> 3;")
    lines.append("}")
    assert len(lines) == 40
    return "\n".join(lines) + "\n"


def current_gate_files():
    files = {"tools/landing_gate.py": TOOL.read_bytes()}
    for path in sorted(REAL_RULES.glob("*.py")):
        files[f"tools/landing_rules/{path.name}"] = path.read_bytes()
    return files


_GENERATED_FILLER_PATH = None


def generated_filler_path():
    global _GENERATED_FILLER_PATH
    if _GENERATED_FILLER_PATH is None:
        WORK.mkdir(parents=True, exist_ok=True)
        _GENERATED_FILLER_PATH = WORK / "gen_001_filler.c"
        _GENERATED_FILLER_PATH.write_text(
            "\n".join(
                f"static const unsigned gen_001_value_{index:05d} = {index}u;"
                for index in range(10100)
            )
            + "\n",
            encoding="utf-8",
        )
    return _GENERATED_FILLER_PATH


def write_ignored_inputs(repo):
    rom_dir = repo / "rom"
    rom_dir.mkdir(parents=True, exist_ok=True)
    (rom_dir / "ristar.md").write_bytes(fake_rom_bytes())
    gen_dir = repo / "build" / "gen"
    gen_dir.mkdir(parents=True, exist_ok=True)
    (gen_dir / "gen_000.c").write_text(fake_generated_c(), encoding="utf-8")
    shutil.copyfile(generated_filler_path(), gen_dir / "gen_001.c")
    (gen_dir / "functions.json").write_text("{}\n", encoding="utf-8")


def write_base_files(
    repo, files=None, gate_files=None, include_gate=True, dev_script=None
):
    (repo / ".gitignore").write_text(
        "/rom/*\n!/rom/SHA1SUMS\n/build/\n/result\n/result-*\n/local/\n",
        encoding="utf-8",
    )
    (repo / "hello.txt").write_text("base\n", encoding="utf-8")
    dev = repo / "dev"
    dev.write_text(
        dev_script if dev_script is not None else DEV_SCRIPT, encoding="utf-8"
    )
    dev.chmod(0o755)
    tracked = [".gitignore", "hello.txt", "dev"]
    write_ignored_inputs(repo)
    (repo / "rom" / "SHA1SUMS").write_text(
        f"{fake_rom_sha1()}  ristar.md\n", encoding="utf-8"
    )
    tracked.append("rom/SHA1SUMS")
    if include_gate:
        gate_map = gate_files if gate_files is not None else current_gate_files()
        for relative, data in gate_map.items():
            path = repo / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            if isinstance(data, str):
                data = data.encode("utf-8")
            path.write_bytes(data)
            tracked.append(relative)
    for relative, content in (files or {}).items():
        path = repo / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
        tracked.append(relative)
    git(repo, "add", *tracked)
    git(repo, "commit", "-q", "-m", "Base commit")
    return git_out(repo, "rev-parse", "HEAD")


def make_base_repo(case_dir, files=None, gate_files=None, include_gate=True):
    repo = case_dir / "repo"
    init_repo(repo)
    base = write_base_files(
        repo, files, gate_files=gate_files, include_gate=include_gate
    )
    return repo, base


def write_manifest(path, pass_name, base, patches=(), allow=(), extra=(), checks=None):
    if checks is None:
        checks = DEFAULT_CHECKS
    lines = [f"pass {pass_name}", f"base {base}"]
    for patch_path, digest in patches:
        lines.append(f"patch {patch_path} sha256={digest}")
    for pattern in allow:
        lines.append(f"allow {pattern}")
    for target, expression, timeout in checks:
        line = f"check {target} expect={expression}"
        if timeout is not None:
            line += f" timeout={timeout}"
        lines.append(line)
    lines.extend(extra)
    Path(path).write_text("\n".join(lines) + "\n", encoding="utf-8")


def make_standard_case(
    case_dir,
    pass_name="clean",
    message="Feature change",
    allow=(),
    extra_manifest=(),
    manifest_base=None,
    checks=None,
    gate_files=None,
    include_gate=True,
):
    repo, base = make_base_repo(
        case_dir, gate_files=gate_files, include_gate=include_gate
    )
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(git_patch(repo, "-c", "diff.mnemonicPrefix=false", "-c", "diff.noprefix=false", "diff"), encoding="utf-8")
    git(repo, "add", "hello.txt")
    git(repo, "commit", "-q", "-m", message)
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        pass_name,
        manifest_base if manifest_base is not None else base,
        [(str(patch), sha256_file(patch))],
        allow=allow,
        extra=extra_manifest,
        checks=checks,
    )
    return SimpleNamespace(
        repo=repo, base=base, tip=tip, patch=patch, manifest=manifest
    )


def make_extra_file_case(case_dir, pass_name, allow=(), checks=None):
    repo, base = make_base_repo(case_dir, files={"extra.txt": "original\n"})
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(git_patch(repo, "-c", "diff.mnemonicPrefix=false", "-c", "diff.noprefix=false", "diff"), encoding="utf-8")
    (repo / "extra.txt").write_text("changed\n", encoding="utf-8")
    git(repo, "add", "hello.txt", "extra.txt")
    git(repo, "commit", "-q", "-m", "Feature change and extra")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        pass_name,
        base,
        [(str(patch), sha256_file(patch))],
        allow=allow,
        checks=checks,
    )
    return SimpleNamespace(
        repo=repo, base=base, tip=tip, patch=patch, manifest=manifest
    )


def run_gate(repo, base, tip, manifest, manifest_sha256=None, tool=None, bootstrap=False, env=None):
    digest = (
        manifest_sha256 if manifest_sha256 is not None else sha256_file(manifest)
    )
    command = [
        sys.executable,
        str(tool if tool is not None else TOOL),
        "--repo",
        str(repo),
        "--base",
        str(base),
        "--tip",
        str(tip),
        "--manifest",
        str(manifest),
        "--manifest-sha256",
        digest,
    ]
    if bootstrap:
        command.append("--bootstrap")
    proc = subprocess.run(
        command,
        cwd=str(ROOT),
        env=env if env is not None else clean_environment(),
        capture_output=True,
        text=True,
    )
    lines = [line for line in proc.stdout.splitlines() if line.strip()]
    return SimpleNamespace(
        returncode=proc.returncode,
        stdout=proc.stdout,
        stderr=proc.stderr,
        lines=lines,
        last=lines[-1] if lines else "",
    )


def assert_pass(result, repo, tip, manifest):
    require(
        result.returncode == 0,
        "exit 0 and PASS",
        f"exit {result.returncode}, stdout={result.stdout!r}, stderr={result.stderr!r}",
    )
    require(
        bool(result.last) and result.last.split()[0] == "PASS:",
        "last line starting PASS:",
        f"last line {result.last!r}",
    )
    require(
        result.last.startswith("PASS: landing-gate pass="),
        "PASS: landing-gate pass=... last line",
        f"last line {result.last!r}",
    )
    ok_path = Path(repo) / "build" / "landing" / f"{tip}.ok"
    require(ok_path.is_file(), f"ok file {ok_path} exists", f"missing {ok_path}")
    content = ok_path.read_text(encoding="utf-8")
    require(
        result.last in content,
        "ok file contains the PASS line",
        f"ok content {content!r}",
    )
    require(
        sha256_file(manifest) in content,
        "ok file contains the manifest sha256",
        f"ok content {content!r}",
    )


def assert_fail(result, rule_id, repo, tip, expected=None):
    FAIL_REPOS.append((Path(repo), tip))
    require(
        result.returncode == 1,
        f"exit 1 and FAIL {rule_id}",
        f"exit {result.returncode}, stdout={result.stdout!r}, stderr={result.stderr!r}",
    )
    require(
        bool(result.last) and result.last.split()[0] == "FAIL:",
        "last line starting FAIL:",
        f"last line {result.last!r}",
    )
    require(
        result.last.startswith("FAIL: landing-gate pass="),
        "FAIL: landing-gate pass=... last line",
        f"last line {result.last!r}",
    )
    matching = [
        line for line in result.lines if line.startswith(f"landing-gate: {rule_id} ")
    ]
    require(
        bool(matching),
        f"failure line for rule {rule_id}",
        f"stdout={result.stdout!r}",
    )
    if expected is not None:
        require(
            any(expected in line for line in matching),
            f"{rule_id} failure line containing {expected!r}",
            f"stdout={result.stdout!r}",
        )


def case_clean(case_dir):
    case = make_standard_case(case_dir)
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)


def case_unlisted_file(case_dir):
    case = make_extra_file_case(case_dir, "unlisted")
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G3", case.repo, case.tip, expected="extra.txt")


def case_allowed_file(case_dir):
    case = make_extra_file_case(case_dir, "allowed", allow=("extra.txt",))
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)


def case_not_descendant(case_dir):
    repo, initial = make_base_repo(case_dir)
    (repo / "hello.txt").write_text("main\n", encoding="utf-8")
    git(repo, "add", "hello.txt")
    git(repo, "commit", "-q", "-m", "Main change")
    base = git_out(repo, "rev-parse", "HEAD")
    git(repo, "checkout", "-q", "-b", "side", initial)
    (repo / "hello.txt").write_text("side\n", encoding="utf-8")
    git(repo, "add", "hello.txt")
    git(repo, "commit", "-q", "-m", "Side change")
    tip = git_out(repo, "rev-parse", "HEAD")
    patch = case_dir / "change.patch"
    patch.write_text(git_patch(repo, "-c", "diff.mnemonicPrefix=false", "-c", "diff.noprefix=false", "diff", base, tip), encoding="utf-8")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "side",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G1", repo, tip)


def case_tip_equals_base(case_dir):
    repo, base = make_base_repo(case_dir)
    manifest = case_dir / "manifest.txt"
    write_manifest(manifest, "same", base)
    result = run_gate(repo, base, base, manifest)
    assert_fail(result, "G1", repo, base)


def case_dirty_tree(case_dir):
    case = make_standard_case(case_dir, pass_name="dirty")
    (case.repo / "hello.txt").write_text("base\nfeature\ndirty\n", encoding="utf-8")
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G2", case.repo, case.tip)


def case_head_not_tip(case_dir):
    case = make_standard_case(case_dir, pass_name="head")
    git(case.repo, "checkout", "-q", "--detach", case.base)
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G2", case.repo, case.tip)


def case_private_tracked(case_dir):
    repo, base = make_base_repo(case_dir)
    throwaway_local(repo).mkdir()
    (throwaway_local(repo) / "note.txt").write_text("private\n", encoding="utf-8")
    git(repo, "add", "-f", "local/note.txt")
    git(repo, "commit", "-q", "-m", "Add local note")
    tip = git_out(repo, "rev-parse", "HEAD")
    patch = case_dir / "change.patch"
    patch.write_text(git_patch(repo, "-c", "diff.mnemonicPrefix=false", "-c", "diff.noprefix=false", "diff", base, tip), encoding="utf-8")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "private",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G4", repo, tip, expected="local/note.txt")


def case_gitignore_build(case_dir):
    repo, base = make_base_repo(case_dir)
    (repo / ".gitignore").write_text("/rom/*\n/local/\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(git_patch(repo, "-c", "diff.mnemonicPrefix=false", "-c", "diff.noprefix=false", "diff"), encoding="utf-8")
    git(repo, "add", ".gitignore")
    git(repo, "commit", "-q", "-m", "Drop build ignore")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "ignore",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G4", repo, tip, expected="build/")


def case_coauthored_message(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="coauthored",
        message="Feature change\n\nCo-Authored-By: someone",
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G7", case.repo, case.tip, expected="co-authored-by")


def case_message_words(case_dir):
    bad_dir = case_dir / "bad"
    bad_dir.mkdir()
    bad = make_standard_case(
        bad_dir,
        pass_name="words-bad",
        message="Use Sonnet 4 for this change",
    )
    bad_result = run_gate(bad.repo, bad.base, bad.tip, bad.manifest)
    assert_fail(bad_result, "G7", bad.repo, bad.tip, expected="sonnet")

    good_dir = case_dir / "good"
    good_dir.mkdir()
    good = make_standard_case(
        good_dir,
        pass_name="words-good",
        message="Add sonnets and opusculum notes",
    )
    good_result = run_gate(good.repo, good.base, good.tip, good.manifest)
    assert_pass(good_result, good.repo, good.tip, good.manifest)


def case_merge_commit(case_dir):
    repo, base = make_base_repo(
        case_dir, files={"feature.txt": "base\n", "main.txt": "base\n"}
    )
    main_branch = git_out(repo, "symbolic-ref", "--short", "HEAD")
    git(repo, "checkout", "-q", "-b", "feature")
    (repo / "feature.txt").write_text("feature\n", encoding="utf-8")
    git(repo, "add", "feature.txt")
    git(repo, "commit", "-q", "-m", "Feature work")
    git(repo, "checkout", "-q", main_branch)
    (repo / "main.txt").write_text("main\n", encoding="utf-8")
    git(repo, "add", "main.txt")
    git(repo, "commit", "-q", "-m", "Main work")
    git(repo, "merge", "-q", "--no-ff", "-m", "Merge feature", "feature")
    tip = git_out(repo, "rev-parse", "HEAD")
    patch = case_dir / "change.patch"
    patch.write_text(git_patch(repo, "-c", "diff.mnemonicPrefix=false", "-c", "diff.noprefix=false", "diff", base, tip), encoding="utf-8")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "merge",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G7", repo, tip, expected="merge commit")


def case_patch_hash(case_dir):
    case = make_standard_case(case_dir, pass_name="patchhash")
    case.patch.write_text(
        case.patch.read_text(encoding="utf-8") + "\n", encoding="utf-8"
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G0", case.repo, case.tip, expected="sha256 mismatch")


def case_manifest_base(case_dir):
    case = make_standard_case(case_dir, pass_name="badbase")
    write_manifest(
        case.manifest,
        "badbase",
        case.tip,
        [(str(case.patch), sha256_file(case.patch))],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(
        result, "G0", case.repo, case.tip, expected="differs from resolved --base"
    )


def case_unknown_directive(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="unknown",
        extra_manifest=("bogus value",),
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G0", case.repo, case.tip, expected="unknown directive")


def case_rule_modules(case_dir):
    require(
        REAL_RULES.is_dir() and (REAL_RULES / "__init__.py").is_file(),
        "tools/landing_rules/__init__.py exists",
        f"missing {REAL_RULES / '__init__.py'}",
    )

    fail_dir = case_dir / "failure"
    fail_dir.mkdir()
    fail_tools = fail_dir / "tools_scratch"
    shutil.copytree(REAL_RULES, fail_tools / "landing_rules")
    shutil.copy2(TOOL, fail_tools / "landing_gate.py")
    (fail_tools / "landing_rules" / "checking.py").write_text(
        'def rules(context):\n    return [("G9", ["module says no"])]\n',
        encoding="utf-8",
    )
    fail_gate_files = {
        "tools/landing_gate.py": (fail_tools / "landing_gate.py").read_bytes()
    }
    for path in sorted((fail_tools / "landing_rules").glob("*.py")):
        fail_gate_files[f"tools/landing_rules/{path.name}"] = path.read_bytes()
    fail_case = make_standard_case(
        fail_dir, pass_name="rulefail", gate_files=fail_gate_files
    )
    fail_result = run_gate(
        fail_case.repo,
        fail_case.base,
        fail_case.tip,
        fail_case.manifest,
        tool=fail_tools / "landing_gate.py",
    )
    assert_fail(
        fail_result, "G9", fail_case.repo, fail_case.tip, expected="module says no"
    )
    require(
        "first=G9" in fail_result.last,
        "FAIL line naming first=G9",
        f"last line {fail_result.last!r}",
    )

    error_dir = case_dir / "error"
    error_dir.mkdir()
    error_tools = error_dir / "tools_scratch"
    shutil.copytree(REAL_RULES, error_tools / "landing_rules")
    shutil.copy2(TOOL, error_tools / "landing_gate.py")
    (error_tools / "landing_rules" / "boom.py").write_text(
        'def rules(context):\n    raise RuntimeError("boom from module")\n',
        encoding="utf-8",
    )
    error_gate_files = {
        "tools/landing_gate.py": (error_tools / "landing_gate.py").read_bytes()
    }
    for path in sorted((error_tools / "landing_rules").glob("*.py")):
        error_gate_files[f"tools/landing_rules/{path.name}"] = path.read_bytes()
    error_case = make_standard_case(
        error_dir, pass_name="ruleerror", gate_files=error_gate_files
    )
    error_result = run_gate(
        error_case.repo,
        error_case.base,
        error_case.tip,
        error_case.manifest,
        tool=error_tools / "landing_gate.py",
    )
    assert_fail(
        error_result, "boom", error_case.repo, error_case.tip, expected="error"
    )
    require(
        "boom from module" in error_result.stdout,
        "module exception text in output",
        f"stdout={error_result.stdout!r}",
    )


def case_real_rules_g5(case_dir):
    repo, base = make_base_repo(case_dir)
    rom_bytes = fake_rom_bytes()
    start = 4096
    hex_text = " ".join(
        f"0x{value:02x}" for value in rom_bytes[start : start + 48]
    )
    (repo / "leak.txt").write_text(hex_text + "\n", encoding="utf-8")
    git(repo, "add", "leak.txt")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
            "--cached",
        ),
        encoding="utf-8",
    )
    git(repo, "commit", "-q", "-m", "Add bytes note")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "realrules",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    require(
        result.returncode == 1,
        "exit 1 and FAIL: landing-gate",
        f"exit {result.returncode}, stdout={result.stdout!r}, stderr={result.stderr!r}",
    )
    require(
        result.last.startswith("FAIL: landing-gate"),
        "last line starting FAIL: landing-gate",
        f"last line {result.last!r}",
    )
    require(
        any(line.startswith("landing-gate: G5") for line in result.lines),
        "output with a landing-gate: G5 line",
        f"stdout={result.stdout!r}",
    )


def case_no_ok_on_fail(case_dir):
    found = []
    for repo, tip in FAIL_REPOS:
        landing = repo / "build" / "landing"
        if landing.exists():
            for path in sorted(landing.glob("*.ok")):
                found.append(str(path))
        target = landing / f"{tip}.ok"
        if target.exists():
            found.append(str(target))
    require(
        not found,
        "no .ok files in FAIL case repositories",
        f"found {found}",
    )


def run_land(
    repo, main, base, tip, manifest, manifest_sha256=None, bootstrap=False, env=None
):
    digest = (
        manifest_sha256 if manifest_sha256 is not None else sha256_file(manifest)
    )
    command = [
        sys.executable,
        str(TOOL),
        "land",
        "--repo",
        str(repo),
        "--main",
        str(main),
        "--base",
        str(base),
        "--tip",
        str(tip),
        "--manifest",
        str(manifest),
        "--manifest-sha256",
        digest,
    ]
    if bootstrap:
        command.append("--bootstrap")
    proc = subprocess.run(
        command,
        cwd=str(ROOT),
        env=env if env is not None else clean_environment(),
        capture_output=True,
        text=True,
    )
    lines = [line for line in proc.stdout.splitlines() if line.strip()]
    return SimpleNamespace(
        returncode=proc.returncode,
        stdout=proc.stdout,
        stderr=proc.stderr,
        lines=lines,
        last=lines[-1] if lines else "",
    )


def assert_land_fail(result, step, expected=None):
    require(
        result.returncode == 1,
        f"exit 1 and FAIL land {step}",
        f"exit {result.returncode}, stdout={result.stdout!r}, stderr={result.stderr!r}",
    )
    require(
        result.last.startswith(f"FAIL: land {step}"),
        f"last line starting FAIL: land {step}",
        f"last line {result.last!r}, stdout={result.stdout!r}",
    )
    if expected is not None:
        require(
            expected in result.last,
            f"FAIL: land {step} detail containing {expected!r}",
            f"last line {result.last!r}",
        )


def make_land_case(
    case_dir,
    pass_name="land-clean",
    checks=None,
    files=None,
    gate_files=None,
    include_gate=True,
):
    main = case_dir / "main"
    init_repo(main, branch="main")
    base = write_base_files(
        main, files=files, gate_files=gate_files, include_gate=include_gate
    )
    repo = case_dir / "pass"
    git(main, "worktree", "add", "-q", "-b", "pass", str(repo), base)
    write_ignored_inputs(repo)
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", "hello.txt")
    git(repo, "commit", "-q", "-m", "Feature change")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        pass_name,
        base,
        [(str(patch), sha256_file(patch))],
        checks=checks,
    )
    return SimpleNamespace(
        main=main,
        repo=repo,
        base=base,
        tip=tip,
        patch=patch,
        manifest=manifest,
        pass_name=pass_name,
    )


def case_check_pass(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="checkpass",
        checks=[("check-ok", "^PASS: check-ok n=1$", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)
    require("checks=1" in result.last, "PASS line with checks=1", result.last)
    log_path = case.repo / "build" / "landing" / case.tip / "check-ok.log"
    require(log_path.is_file(), f"log file {log_path} exists", f"missing {log_path}")
    require(
        "PASS: check-ok n=1" in log_path.read_text(encoding="utf-8"),
        "log contains check output",
        log_path.read_text(encoding="utf-8"),
    )
    ok_path = case.repo / "build" / "landing" / f"{case.tip}.ok"
    require(
        "check check-ok PASS: check-ok n=1" in ok_path.read_text(encoding="utf-8"),
        "ok file has check line",
        ok_path.read_text(encoding="utf-8"),
    )


def case_check_bad(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="checkbad",
        checks=[("check-bad", "^PASS: check-bad", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G6", case.repo, case.tip, expected="check-bad")
    require("exit=1" in result.stdout, "G6 line with exit=1", result.stdout)
    require(
        'last="FAIL: check-bad broken"' in result.stdout,
        "G6 line with last output",
        result.stdout,
    )


def case_check_liar(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="checkliar",
        checks=[("check-liar", "^PASS: check-liar", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G6", case.repo, case.tip, expected="check-liar")
    require("exit=1" in result.stdout, "G6 line with exit=1", result.stdout)
    require(
        'last="PASS: check-liar n=1"' in result.stdout,
        "G6 line with PASS output",
        result.stdout,
    )


def case_check_mismatch(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="checktwo",
        checks=[("check-two", "^PASS: check-two n=1$", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G6", case.repo, case.tip, expected="check-two")
    require("exit=0" in result.stdout, "G6 line with exit=0", result.stdout)
    require(
        'last="PASS: check-two n=2"' in result.stdout,
        "G6 line with last output",
        result.stdout,
    )


def case_check_quiet(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="checkquiet",
        checks=[("check-quiet", "^PASS: check-quiet", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G6", case.repo, case.tip, expected="check-quiet")
    require("exit=0" in result.stdout, "G6 line with exit=0", result.stdout)
    require('last=""' in result.stdout, "G6 line with empty last line", result.stdout)


def case_check_dirty(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="checkdirty",
        checks=[("check-dirty", "^PASS: check-dirty", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(
        result,
        "G6",
        case.repo,
        case.tip,
        expected="a check left the tree dirty",
    )
    require("hello.txt" in result.stdout, "G6 dirty line names hello.txt", result.stdout)


def case_check_timeout(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="checktimeout",
        checks=[("check-slow", "^PASS: check-slow", 2)],
    )
    started = time.monotonic()
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    elapsed = time.monotonic() - started
    assert_fail(result, "G6", case.repo, case.tip, expected="timeout after 2 s")
    require(
        elapsed < 15,
        "timeout case finishes in under 15 seconds",
        f"elapsed {elapsed:.1f}s, stdout={result.stdout!r}",
    )


def case_no_check_line(case_dir):
    case = make_standard_case(case_dir, pass_name="nocheck", checks=[])
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(
        result,
        "G6",
        case.repo,
        case.tip,
        expected="manifest lists no check",
    )


def case_g6_not_run(case_dir):
    case = make_extra_file_case(
        case_dir,
        "g6skip",
        checks=[("check-ok", "^PASS: check-ok n=1$", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G3", case.repo, case.tip, expected="extra.txt")
    require("G6 not run" in result.stdout, "G6 not run message", result.stdout)
    log_path = case.repo / "build" / "landing" / case.tip / "check-ok.log"
    require(
        not log_path.exists(),
        f"no log file {log_path} when G6 skipped",
        f"found {log_path}",
    )


def case_invalid_check_regex(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="badregex",
        checks=[("check-ok", "^PASS: check-ok (", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G0", case.repo, case.tip, expected="invalid regular expression")


def case_land_clean(case_dir):
    case = make_land_case(case_dir, pass_name="land-clean")
    result = run_land(case.repo, case.main, case.base, case.tip, case.manifest)
    require(
        result.returncode == 0,
        "exit 0 and PASS: land",
        f"exit {result.returncode}, stdout={result.stdout!r}, stderr={result.stderr!r}",
    )
    require(
        result.last.startswith("PASS: land pass=land-clean "),
        "PASS: land line",
        f"last line {result.last!r}",
    )
    require(
        f"main={case.base[:12]}->{case.tip[:12]}" in result.last,
        "land line names base->tip",
        result.last,
    )
    require("checks=1" in result.last, "land line names checks=1", result.last)
    head = git_out(case.main, "rev-parse", "HEAD")
    require(head == case.tip, "main HEAD is tip", f"HEAD {head} tip {case.tip}")
    log_path = throwaway_local(case.main) / "landing-log.txt"
    require(log_path.is_file(), f"log file {log_path} exists", f"missing {log_path}")
    content = log_path.read_text(encoding="utf-8")
    digest = sha256_file(case.manifest)
    matching = [
        line for line in content.splitlines() if f"manifest_sha256={digest}" in line
    ]
    require(
        len(matching) == 1,
        f"one landing-log line with manifest_sha256={digest}",
        content,
    )
    line = matching[0]
    require(
        "pass=land-clean" in line
        and f"base={case.base}" in line
        and f"tip={case.tip}" in line
        and "checks=1" in line,
        "landing-log line has pass, base, tip and checks",
        line,
    )
    require(
        "  check check-ok PASS: check-ok n=1" in content,
        "landing-log line has check record",
        content,
    )


def case_land_gate_fails(case_dir):
    case = make_land_case(
        case_dir,
        pass_name="land-gate-fail",
        checks=[("check-bad", "^PASS: check-bad", 60)],
    )
    result = run_land(case.repo, case.main, case.base, case.tip, case.manifest)
    assert_land_fail(result, "L3")
    require(
        "landing-gate: G6 check-bad" in result.stdout,
        "gate failure lines before L3 line",
        result.stdout,
    )
    head = git_out(case.main, "rev-parse", "HEAD")
    require(head == case.base, "main HEAD is still base", f"HEAD {head}")
    log_path = throwaway_local(case.main) / "landing-log.txt"
    require(
        not log_path.exists() or log_path.read_text(encoding="utf-8") == "",
        "no landing-log line after L3 failure",
        log_path.read_text(encoding="utf-8") if log_path.exists() else "",
    )


def case_land_main_moved(case_dir):
    case = make_land_case(case_dir, pass_name="land-moved")
    (case.main / "main-extra.txt").write_text("extra\n", encoding="utf-8")
    git(case.main, "add", "main-extra.txt")
    git(case.main, "commit", "-q", "-m", "Main extra")
    moved = git_out(case.main, "rev-parse", "HEAD")
    result = run_land(case.repo, case.main, case.base, case.tip, case.manifest)
    assert_land_fail(result, "L2")
    head = git_out(case.main, "rev-parse", "HEAD")
    require(head == moved, "main HEAD unchanged", f"HEAD {head} expected {moved}")
    require(
        not (throwaway_local(case.main) / "landing-log.txt").exists(),
        "no landing log when main moved",
        "landing log exists",
    )


def case_land_main_dirty(case_dir):
    case = make_land_case(case_dir, pass_name="land-dirty")
    (case.main / "hello.txt").write_text("dirty main\n", encoding="utf-8")
    result = run_land(case.repo, case.main, case.base, case.tip, case.manifest)
    assert_land_fail(result, "L2")
    head = git_out(case.main, "rev-parse", "HEAD")
    require(head == case.base, "main HEAD is still base", f"HEAD {head}")
    require(
        (case.main / "hello.txt").read_text(encoding="utf-8") == "dirty main\n",
        "tracked modification still present",
        (case.main / "hello.txt").read_text(encoding="utf-8"),
    )
    status = git_out(
        case.main, "status", "--porcelain", "--untracked-files=no"
    )
    require("hello.txt" in status, "status still shows modification", status)


def case_land_main_untracked(case_dir):
    case = make_land_case(case_dir, pass_name="land-untracked")
    untracked = case.main / "untracked.txt"
    untracked.write_text("keep\n", encoding="utf-8")
    result = run_land(case.repo, case.main, case.base, case.tip, case.manifest)
    require(
        result.returncode == 0 and result.last.startswith("PASS: land "),
        "land succeeds with untracked file in main",
        f"exit {result.returncode}, stdout={result.stdout!r}, stderr={result.stderr!r}",
    )
    head = git_out(case.main, "rev-parse", "HEAD")
    require(head == case.tip, "main HEAD is tip", f"HEAD {head}")
    require(
        untracked.is_file() and untracked.read_text(encoding="utf-8") == "keep\n",
        "untracked file still present",
        f"exists={untracked.exists()}",
    )


def case_land_main_branch(case_dir):
    case = make_land_case(case_dir, pass_name="land-branch")
    git(case.main, "checkout", "-q", "-b", "other")
    result = run_land(case.repo, case.main, case.base, case.tip, case.manifest)
    assert_land_fail(result, "L2")
    head = git_out(case.main, "rev-parse", "HEAD")
    require(head == case.base, "main HEAD is still base", f"HEAD {head}")
    require(
        git_out(case.main, "symbolic-ref", "--short", "HEAD") == "other",
        "main branch still other",
        git_out(case.main, "symbolic-ref", "--short", "HEAD"),
    )


def case_land_l1(case_dir):
    same_dir = case_dir / "same"
    same_dir.mkdir()
    case = make_land_case(same_dir, pass_name="land-same")
    same_result = run_land(
        case.repo, case.repo, case.base, case.tip, case.manifest
    )
    assert_land_fail(same_result, "L1")
    require(
        git_out(case.main, "rev-parse", "HEAD") == case.base,
        "main unchanged after same-dir L1 failure",
        git_out(case.main, "rev-parse", "HEAD"),
    )

    unrelated_dir = case_dir / "unrelated"
    unrelated_dir.mkdir()
    unrelated = unrelated_dir / "main"
    init_repo(unrelated, branch="main")
    unrelated_base = write_base_files(unrelated)
    unrelated_result = run_land(
        case.repo, unrelated, case.base, case.tip, case.manifest
    )
    assert_land_fail(unrelated_result, "L1")
    require(
        git_out(unrelated, "rev-parse", "HEAD") == unrelated_base,
        "unrelated main unchanged after L1 failure",
        git_out(unrelated, "rev-parse", "HEAD"),
    )


def git_argument_tokens(source):
    tree = ast.parse(source)
    tokens = []

    def add_strings(node):
        for sub in ast.walk(node):
            if isinstance(sub, ast.Constant) and isinstance(sub.value, str):
                tokens.extend(sub.value.split())

    for node in ast.walk(tree):
        if not isinstance(node, ast.Call):
            continue
        func = node.func
        if isinstance(func, ast.Name) and func.id == "run_git":
            for arg in node.args[1:]:
                add_strings(arg)
        elif isinstance(func, ast.Attribute) and func.attr == "git":
            for arg in node.args:
                add_strings(arg)
        else:
            name = func.attr if isinstance(func, ast.Attribute) else ""
            if name not in ("run", "Popen", "call", "check_call", "check_output"):
                continue
            for arg in node.args:
                if (
                    isinstance(arg, ast.List)
                    and arg.elts
                    and isinstance(arg.elts[0], ast.Constant)
                    and arg.elts[0].value == "git"
                ):
                    for elt in arg.elts:
                        add_strings(elt)
                elif (
                    isinstance(arg, ast.Constant)
                    and isinstance(arg.value, str)
                    and "git" in arg.value.split()
                ):
                    add_strings(arg)
    return tokens


def case_source_scan(case_dir):
    source = TOOL.read_text(encoding="utf-8")
    tokens = git_argument_tokens(source)
    merge_tokens = [token for token in tokens if token == "merge"]
    require(
        len(merge_tokens) == 1,
        "exactly one merge git argument",
        f"git arguments with merge: {tokens}",
    )
    for forbidden in (
        "reset",
        "clean",
        "stash",
        "push",
        "rebase",
        "--force",
        "checkout",
    ):
        require(
            forbidden not in tokens,
            f"no {forbidden} git argument",
            f"found {forbidden} in git arguments: {tokens}",
        )


def case_gate_code_tip_changed(case_dir):
    repo, base = make_base_repo(case_dir)
    gate_path = repo / "tools" / "landing_gate.py"
    gate_path.write_text(
        gate_path.read_text(encoding="utf-8") + "tip_marker = 1\n",
        encoding="utf-8",
    )
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", "tools/landing_gate.py")
    git(repo, "commit", "-q", "-m", "Change gate")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "gatecode",
        base,
        [(str(patch), sha256_file(patch))],
        extra=("harness tools/landing_gate.py",),
    )
    tip_tools = case_dir / "tip_tools"
    tip_tools.mkdir()
    shutil.copy2(TOOL, tip_tools / "landing_gate.py")
    shutil.copytree(REAL_RULES, tip_tools / "landing_rules")
    shutil.copy2(gate_path, tip_tools / "landing_gate.py")
    result = run_gate(
        repo, base, tip, manifest, tool=tip_tools / "landing_gate.py"
    )
    assert_fail(result, "G0", repo, tip, expected="gate code differs")


def case_gate_code_base_missing_module(case_dir):
    gate_files = current_gate_files()
    gate_files.pop("tools/landing_rules/rom_data.py")
    case = make_standard_case(
        case_dir, pass_name="gatebase", gate_files=gate_files
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(
        result,
        "G0",
        case.repo,
        case.tip,
        expected="gate code differs",
    )


def case_gate_code_running_missing_module(case_dir):
    case = make_standard_case(case_dir, pass_name="gaterunning")
    scratch_tools = case_dir / "scratch_tools"
    scratch_tools.mkdir()
    shutil.copy2(TOOL, scratch_tools / "landing_gate.py")
    (scratch_tools / "landing_rules").mkdir()
    shutil.copy2(
        REAL_RULES / "__init__.py",
        scratch_tools / "landing_rules" / "__init__.py",
    )
    result = run_gate(
        case.repo,
        case.base,
        case.tip,
        case.manifest,
        tool=scratch_tools / "landing_gate.py",
    )
    assert_fail(
        result, "G0", case.repo, case.tip, expected="gate code differs"
    )


def case_gate_code_clean(case_dir):
    case = make_standard_case(case_dir, pass_name="gateclean")
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)
    fields = dict(
        part.split("=", 1) for part in result.last.split() if "=" in part
    )
    rules = fields.get("rules", "")
    require(
        "G5" in rules.split(","),
        "rules= field contains G5",
        f"last line {result.last!r}",
    )


def marker_pids(marker):
    found = []
    target = marker.encode("utf-8")
    for entry in Path("/proc").iterdir():
        if not entry.name.isdigit():
            continue
        try:
            raw = (entry / "cmdline").read_bytes()
        except OSError:
            continue
        parts = raw.split(b"\0")
        if any(part == target for part in parts):
            found.append(int(entry.name))
    return found


def case_check_bg_process_killed(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="bgprocess",
        checks=[("check-bg", "^PASS: check-bg n=1$", 60)],
    )
    marker = "300.123"
    try:
        result = run_gate(case.repo, case.base, case.tip, case.manifest)
        assert_pass(result, case.repo, case.tip, case.manifest)
        remaining = marker_pids(marker)
        require(
            not remaining,
            "no background check process remains",
            f"remaining pids {remaining}",
        )
    finally:
        for pid in marker_pids(marker):
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass


def case_check_makeflags_cleared(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="makeflags",
        checks=[("check-makeflags", "^PASS: check-makeflags", 60)],
    )
    makefile = case_dir / "Makefile"
    makefile.write_text(
        "gate:\n"
        "\t$(PYTHON) \"$(TOOL)\" --repo \"$(REPO)\" --base \"$(BASE)\" "
        "--tip \"$(TIP)\" --manifest \"$(MANIFEST)\" "
        "--manifest-sha256 \"$(MANIFEST_SHA256)\"\n",
        encoding="utf-8",
    )
    command = [
        "make",
        "--no-print-directory",
        "-C",
        str(case_dir),
        "-f",
        "Makefile",
        "gate",
        f"PYTHON={sys.executable}",
        f"TOOL={TOOL}",
        f"REPO={case.repo}",
        f"BASE={case.base}",
        f"TIP={case.tip}",
        f"MANIFEST={case.manifest}",
        f"MANIFEST_SHA256={sha256_file(case.manifest)}",
        "MAIN=not-used-here",
    ]
    proc = subprocess.run(
        command,
        cwd=str(ROOT),
        env=clean_environment(),
        capture_output=True,
        text=True,
    )
    lines = [line for line in proc.stdout.splitlines() if line.strip()]
    result = SimpleNamespace(
        returncode=proc.returncode,
        stdout=proc.stdout,
        stderr=proc.stderr,
        lines=lines,
        last=lines[-1] if lines else "",
    )
    assert_pass(result, case.repo, case.tip, case.manifest)
    log_path = (
        case.repo
        / "build"
        / "landing"
        / case.tip
        / "check-makeflags.log"
    )
    require(
        log_path.is_file(),
        f"check log {log_path} exists",
        f"missing {log_path}",
    )
    log_text = log_path.read_text(encoding="utf-8")
    require(
        "PASS: check-makeflags" in log_text,
        "check PASS line in log",
        f"log={log_text!r}",
    )
    for leaked in ("BASE=", "TIP=", "MANIFEST=", "MAIN="):
        require(
            leaked not in log_text,
            f"check environment has no {leaked}",
            f"log={log_text!r}",
        )


def case_check_missing_timeout(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="missingtimeout",
        checks=[("check-ok", "^PASS: check-ok n=1$", None)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G0", case.repo, case.tip, expected="timeout")


def case_check_target_escaped(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="escapedtarget",
        checks=[("../../../../escaped", "^PASS: ../../../../escaped", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G0", case.repo, case.tip, expected="invalid check target")
    escaped = Path(
        os.path.normpath(
            case.repo
            / "build"
            / "landing"
            / case.tip
            / "../../../../escaped.log"
        )
    )
    require(
        not escaped.exists(),
        f"no log written outside repository at {escaped}",
        f"found {escaped}",
    )


def case_check_expect_empty(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="emptyexpect",
        checks=[("check-ok", "", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G0", case.repo, case.tip, expected="must start with")


def case_check_expect_other_target(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="otherexpect",
        checks=[("check-ok", "^PASS: other-target", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G0", case.repo, case.tip, expected="must start with")


def case_check_pattern_valid(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="validcheck",
        checks=[("check-ok", "^PASS: check-ok n=1$", 60)],
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)


def case_g2_show_untracked_no(case_dir):
    case = make_standard_case(case_dir, pass_name="untrackedhidden")
    git(case.repo, "config", "status.showUntrackedFiles", "no")
    (case.repo / "untracked.txt").write_text("hidden\n", encoding="utf-8")
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G2", case.repo, case.tip, expected="untracked.txt")


def load_tool_module():
    spec = importlib.util.spec_from_file_location(
        "landing_gate_direct_l4b", TOOL
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def init_land_repos(case_dir, files=None, include_gate=True):
    main = case_dir / "main"
    init_repo(main, branch="main")
    base = write_base_files(main, files=files, include_gate=include_gate)
    repo = case_dir / "pass"
    git(main, "worktree", "add", "-q", "-b", "pass", str(repo), base)
    write_ignored_inputs(repo)
    return main, repo, base


def finish_land_tip(repo, case_dir, pass_name, base, manifest_extra=()):
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
            "--cached",
        ),
        encoding="utf-8",
    )
    git(repo, "commit", "-q", "-m", "Feature change")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        pass_name,
        base,
        [(str(patch), sha256_file(patch))],
        extra=manifest_extra,
    )
    return tip, patch, manifest


def case_unlisted_file_deleted(case_dir):
    repo, base = make_base_repo(case_dir, files={"extra.txt": "original\n"})
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", "hello.txt")
    (repo / "extra.txt").unlink()
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "-m", "Feature change and delete extra")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "deletedextra",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G3", repo, tip, expected="extra.txt")


def case_land_main_moves_during_g6(case_dir):
    main = case_dir / "main"
    init_repo(main, branch="main")
    move_script = f"""#!/bin/sh
case "${{1:-}}" in
  check-move) echo moved > "{main}/during.txt" && git -C "{main}" add during.txt && git -C "{main}" commit -q -m "Check moves main" && echo "PASS: check-move n=1" ;;
  *) echo "unknown target ${{1:-}}" >&2; exit 2 ;;
esac
"""
    base = write_base_files(main, dev_script=move_script)
    repo = case_dir / "pass"
    git(main, "worktree", "add", "-q", "-b", "pass", str(repo), base)
    write_ignored_inputs(repo)
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", "hello.txt")
    git(repo, "commit", "-q", "-m", "Feature change")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "mainmoves",
        base,
        [(str(patch), sha256_file(patch))],
        checks=[("check-move", "^PASS: check-move", 60)],
    )
    result = run_land(repo, main, base, tip, manifest)
    assert_land_fail(result, "L4")
    require(
        "main_moved=no" in result.last,
        "L4 failure contains main_moved=no",
        result.last,
    )
    head = git_out(main, "rev-parse", "HEAD")
    require(
        head != base and head != tip,
        "main HEAD is the check's new commit, not tip",
        f"head={head} base={base} tip={tip}",
    )
    ancestor = git(
        main,
        "merge-base",
        "--is-ancestor",
        tip,
        "HEAD",
        check=False,
    )
    require(
        ancestor.returncode != 0,
        "tip is not merged into main",
        f"tip {tip} is ancestor of main HEAD {head}",
    )


def case_git_environment_dropped(case_dir):
    case = make_standard_case(case_dir, pass_name="gitenv")
    marker = case_dir / "fsmonitor-marker"
    script = case_dir / "fsmonitor.sh"
    script.write_text(
        "#!/bin/sh\n"
        f"echo ran > '{marker}'\n"
        "exit 0\n",
        encoding="utf-8",
    )
    script.chmod(0o755)
    env = clean_environment()
    env["GIT_CONFIG_PARAMETERS"] = f"'core.fsmonitor={script}'"
    result = run_gate(
        case.repo, case.base, case.tip, case.manifest, env=env
    )
    assert_pass(result, case.repo, case.tip, case.manifest)
    require(
        not marker.exists(),
        "fsmonitor program did not run (no marker)",
        f"found {marker}",
    )


def case_allow_non_ascii_path(case_dir):
    repo, base = make_base_repo(case_dir)
    docs = repo / "docs"
    docs.mkdir()
    (docs / "é.md").write_text("accented\n", encoding="utf-8")
    git(repo, "add", "docs/é.md")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
            "--cached",
        ),
        encoding="utf-8",
    )
    git(repo, "commit", "-q", "-m", "Add accented doc")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "allownonascii",
        base,
        [(str(patch), sha256_file(patch))],
        allow=("docs/é.md",),
    )
    result = run_gate(repo, base, tip, manifest)
    assert_pass(result, repo, tip, manifest)


def case_harness_gitattributes_missing(case_dir):
    repo, base = make_base_repo(
        case_dir, files={".gitattributes": "*.c text\n"}
    )
    (repo / ".gitattributes").write_text(
        "*.c text eol=lf\n", encoding="utf-8"
    )
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", ".gitattributes")
    git(repo, "commit", "-q", "-m", "Change attributes")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "harnessgitattributes",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(
        result,
        "G8",
        repo,
        tip,
        expected="harness changed without a harness line: .gitattributes",
    )


def case_harness_rom_scan_tree_missing(case_dir):
    repo, base = make_base_repo(
        case_dir, files={"tools/rom_scan_tree.py": "print('old')\n"}
    )
    (repo / "tools" / "rom_scan_tree.py").write_text(
        "print('new')\n", encoding="utf-8"
    )
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", "tools/rom_scan_tree.py")
    git(repo, "commit", "-q", "-m", "Change scan tool")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "harnessromscantree",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(
        result,
        "G8",
        repo,
        tip,
        expected="harness changed without a harness line: tools/rom_scan_tree.py",
    )


def case_allow_folder_noslash(case_dir):
    repo, base = make_base_repo(case_dir)
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    (repo / "docs").mkdir()
    (repo / "docs" / "x.md").write_text("unlisted\n", encoding="utf-8")
    git(repo, "add", "hello.txt", "docs/x.md")
    git(repo, "commit", "-q", "-m", "Feature and unlisted doc")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "allowfoldernoslash",
        base,
        [(str(patch), sha256_file(patch))],
        allow=("docs",),
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(
        result,
        "G3",
        repo,
        tip,
        expected="not exactly one non-tree entry",
    )


def case_g7_name_digit_refused(case_dir):
    samples = [
        ("Reviewed by Opus4.5", "opus"),
        ("Sonnet4.5", "sonnet"),
        ("gemini2 mixer", "gemini"),
    ]
    for index, (message, expected) in enumerate(samples):
        sub = case_dir / f"digit-{index}"
        sub.mkdir()
        case = make_standard_case(
            sub,
            pass_name=f"g7digit{index}",
            message=message,
        )
        result = run_gate(case.repo, case.base, case.tip, case.manifest)
        assert_fail(result, "G7", case.repo, case.tip, expected=expected)


def case_g7_plural_name_allowed(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="g7plural",
        message="fables",
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)


def case_g7_bare_model_names_refused(case_dir):
    samples = [
        ("Reviewed by Fable", "fable"),
        ("the Opus review", "opus"),
        ("sonnet v4", "sonnet"),
        ("Co authored by X", "co-authored-by"),
    ]
    for index, (message, expected) in enumerate(samples):
        sub = case_dir / f"bare-{index}"
        sub.mkdir()
        case = make_standard_case(
            sub,
            pass_name=f"g7bare{index}",
            message=message,
        )
        result = run_gate(case.repo, case.base, case.tip, case.manifest)
        assert_fail(result, "G7", case.repo, case.tip, expected=expected)


def case_g7_audio_codec_allowed(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="g7codec",
        message="Fix the audio codec path",
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)


def case_g7_always_refused_messages(case_dir):
    samples = [
        ("ChatGPT", "chatgpt"),
        ("gpt5", "gpt5"),
        ("Codex", "codex"),
        ("Anthropic", "anthropic"),
        ("\U0001F916", "\U0001F916"),
        ("Opus 5.5", "opus"),
        ("claude sonnet", "claude"),
        ("DeepSeek", "deepseek"),
    ]
    for index, (message, expected) in enumerate(samples):
        sub = case_dir / f"sample-{index}"
        sub.mkdir()
        case = make_standard_case(
            sub,
            pass_name=f"g7fail{index}",
            message=message,
        )
        result = run_gate(case.repo, case.base, case.tip, case.manifest)
        assert_fail(result, "G7", case.repo, case.tip, expected=expected)


def case_g7_double_space_phrase(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="g7doublespace",
        message="Generated  with",
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(
        result,
        "G7",
        case.repo,
        case.tip,
        expected="generated with",
    )


def case_g7_author_identity(case_dir):
    repo, base = make_base_repo(case_dir)
    git(repo, "config", "user.name", "Claude")
    git(repo, "config", "user.email", "noreply@anthropic.com")
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", "hello.txt")
    git(repo, "commit", "-q", "-m", "Clean message")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "g7identity",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(
        result,
        "G7",
        repo,
        tip,
        expected="noreply@anthropic.com",
    )


def case_g7_versioned_allowed_messages(case_dir):
    samples = [
        ("Opus-style mixer", "opus"),
        ("the fable of the level", "fable"),
        ("a haiku", "haiku"),
        ("Gemini constellation", "gemini"),
    ]
    for index, (message, expected) in enumerate(samples):
        sub = case_dir / f"allowed-{index}"
        sub.mkdir()
        case = make_standard_case(
            sub,
            pass_name=f"g7allowed{index}",
            message=message,
        )
        result = run_gate(case.repo, case.base, case.tip, case.manifest)
        assert_fail(result, "G7", case.repo, case.tip, expected=expected)


def case_land_post_merge_log_fail(case_dir):
    case = make_land_case(case_dir, pass_name="landlogfail")
    owner_local = throwaway_local(case.main)
    owner_local.write_text("owner file\n", encoding="utf-8")
    result = run_land(case.repo, case.main, case.base, case.tip, case.manifest)
    assert_land_fail(result, "L7")
    require(
        "main_moved=yes" in result.last,
        "L7 line contains main_moved=yes",
        result.last,
    )
    require(
        f"main={case.tip}" in result.last,
        "L7 line contains main=<tip>",
        result.last,
    )
    require(
        git_out(case.main, "rev-parse", "HEAD") == case.tip,
        "main HEAD is at tip",
        git_out(case.main, "rev-parse", "HEAD"),
    )
    require(
        owner_local.is_file()
        and owner_local.read_text(encoding="utf-8") == "owner file\n",
        "owner local file preserved",
        f"exists={owner_local.exists()}",
    )


def case_land_premerge_main_moved_no(case_dir):
    case = make_land_case(
        case_dir,
        pass_name="landpremerge",
        checks=[("check-bad", "^PASS: check-bad", 60)],
    )
    result = run_land(case.repo, case.main, case.base, case.tip, case.manifest)
    assert_land_fail(result, "L3")
    require(
        "main_moved=no" in result.last,
        "pre-merge failure contains main_moved=no",
        result.last,
    )
    require(
        git_out(case.main, "rev-parse", "HEAD") == case.base,
        "main HEAD unchanged",
        git_out(case.main, "rev-parse", "HEAD"),
    )


def case_land_main_subdir(case_dir):
    case = make_land_case(case_dir, pass_name="landsubdir")
    subdir = case.main / "src"
    subdir.mkdir()
    result = run_land(case.repo, subdir, case.base, case.tip, case.manifest)
    assert_land_fail(result, "L1", expected="--main is not the top level")
    require(
        result.last.startswith("FAIL: land L1 main_moved=no ")
        and "--main is not the top level of a repository" in result.last,
        "L1 message with main_moved=no",
        result.last,
    )
    require(
        not throwaway_local(subdir).exists(),
        "no local directory created under src",
        f"found {throwaway_local(subdir)}",
    )
    require(
        git_out(case.main, "rev-parse", "HEAD") == case.base,
        "main HEAD unchanged",
        git_out(case.main, "rev-parse", "HEAD"),
    )


def case_land_hooks_disabled(case_dir):
    case = make_land_case(case_dir, pass_name="landhook")
    marker = case_dir / "hook-marker"
    hook = case.main / ".git" / "hooks" / "post-merge"
    hook.parent.mkdir(parents=True, exist_ok=True)
    hook.write_text(
        "#!/bin/sh\necho ran > \"%s\"\n" % marker, encoding="utf-8"
    )
    hook.chmod(0o755)
    result = run_land(case.repo, case.main, case.base, case.tip, case.manifest)
    require(
        result.returncode == 0 and result.last.startswith("PASS: land "),
        "land succeeds",
        f"exit {result.returncode}, stdout={result.stdout!r}, stderr={result.stderr!r}",
    )
    require(
        not marker.exists(),
        f"post-merge hook did not run (no {marker})",
        f"marker exists",
    )
    require(
        git_out(case.main, "rev-parse", "HEAD") == case.tip,
        "main HEAD is tip",
        git_out(case.main, "rev-parse", "HEAD"),
    )


def case_land_l4b_local_file(case_dir):
    main, repo, base = init_land_repos(case_dir)
    owner = throwaway_local(main) / "owner-save.dat"
    owner.parent.mkdir()
    owner.write_text("owner\n", encoding="utf-8")
    throwaway_local(repo).write_text("tracked local\n", encoding="utf-8")
    git(repo, "add", "local")
    tip, _patch, manifest = finish_land_tip(
        repo, case_dir, "landl4blocal", base
    )
    result = run_land(repo, main, base, tip, manifest)
    assert_land_fail(result, "L3")
    require(
        "landing-gate: G4" in result.stdout,
        "command refused by gate rule G4",
        f"stdout={result.stdout!r}",
    )
    require(
        git_out(main, "rev-parse", "HEAD") == base,
        "main HEAD unchanged",
        git_out(main, "rev-parse", "HEAD"),
    )
    require(
        owner.is_file() and owner.read_text(encoding="utf-8") == "owner\n",
        "owner local/owner-save.dat preserved",
        f"exists={owner.exists()}",
    )
    module = load_tool_module()
    prefix = module.land_l4b_problem(str(main), base, tip)
    require(
        prefix == "local",
        "direct L4b reports local",
        f"got {prefix!r}",
    )


def case_land_l4b_rom_file(case_dir):
    main, repo, base = init_land_repos(case_dir)
    owner = main / "rom" / "ristar.md"
    owner_bytes = fake_rom_bytes()
    require(
        owner.is_file() and owner.read_bytes() == owner_bytes,
        "main has ignored ROM after base setup",
        f"exists={owner.exists()}",
    )
    shutil.rmtree(repo / "rom")
    (repo / "rom").write_text("tracked rom\n", encoding="utf-8")
    git(repo, "add", "-A")
    tip, _patch, manifest = finish_land_tip(
        repo, case_dir, "landl4brom", base
    )
    result = run_land(repo, main, base, tip, manifest)
    assert_land_fail(result, "L3")
    require(
        "landing-gate: G4" in result.stdout,
        "command refused by gate rule G4",
        f"stdout={result.stdout!r}",
    )
    require(
        git_out(main, "rev-parse", "HEAD") == base,
        "main HEAD unchanged",
        git_out(main, "rev-parse", "HEAD"),
    )
    require(
        owner.is_file() and owner.read_bytes() == owner_bytes,
        "owner rom/ristar.md preserved",
        f"exists={owner.exists()}",
    )
    module = load_tool_module()
    prefix = module.land_l4b_problem(str(main), base, tip)
    require(
        prefix == "rom",
        "direct L4b reports rom",
        f"got {prefix!r}",
    )


def case_land_l4b_result_symlink(case_dir):
    main, repo, base = init_land_repos(case_dir)
    main_result = main / "result"
    os.symlink("owner-target", main_result)
    (repo / "result").write_text("tracked result\n", encoding="utf-8")
    git(repo, "add", "-f", "result")
    tip, _patch, manifest = finish_land_tip(
        repo, case_dir, "landl4bresult", base
    )
    result = run_land(repo, main, base, tip, manifest)
    assert_land_fail(result, "L4b", expected="result")
    require(
        "result exists in main and is not tracked" in result.last,
        "L4b names result exists in main and is not tracked",
        result.last,
    )
    require(
        git_out(main, "rev-parse", "HEAD") == base,
        "main HEAD unchanged",
        git_out(main, "rev-parse", "HEAD"),
    )
    require(
        os.path.islink(main_result)
        and os.readlink(main_result) == "owner-target",
        "owner result symlink preserved",
        f"islink={os.path.islink(main_result)}",
    )
    module = load_tool_module()
    prefix = module.land_l4b_problem(str(main), base, tip)
    require(
        prefix == "result",
        "direct L4b reports result",
        f"got {prefix!r}",
    )


def case_land_l4b_control_docs(case_dir):
    main, repo, base = init_land_repos(
        case_dir, files={"docs/old.md": "old\n"}
    )
    new_path = repo / "docs" / "new.md"
    new_path.parent.mkdir(parents=True, exist_ok=True)
    new_path.write_text("new\n", encoding="utf-8")
    git(repo, "add", "docs/new.md")
    tip, _patch, manifest = finish_land_tip(
        repo, case_dir, "landl4bdocs", base
    )
    result = run_land(repo, main, base, tip, manifest)
    require(
        result.returncode == 0 and result.last.startswith("PASS: land "),
        "land succeeds adding docs/new.md",
        f"exit {result.returncode}, stdout={result.stdout!r}, stderr={result.stderr!r}",
    )
    require(
        git_out(main, "rev-parse", "HEAD") == tip,
        "main HEAD moved to tip",
        f"HEAD {git_out(main, 'rev-parse', 'HEAD')} tip {tip}",
    )
    landed = main / "docs" / "new.md"
    require(
        landed.is_file() and landed.read_text(encoding="utf-8") == "new\n",
        "docs/new.md landed in main",
        f"exists={landed.exists()}",
    )
    module = load_tool_module()
    prefix = module.land_l4b_problem(str(main), base, tip)
    require(
        prefix is None,
        "direct L4b reports no problem",
        f"got {prefix!r}",
    )


def make_dev_change_case(case_dir, pass_name, extra_manifest=()):
    repo, base = make_base_repo(case_dir)
    dev = repo / "dev"
    dev.write_text(dev.read_text(encoding="utf-8") + "true\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", "dev")
    git(repo, "commit", "-q", "-m", "Change dev")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        pass_name,
        base,
        [(str(patch), sha256_file(patch))],
        extra=extra_manifest,
    )
    return SimpleNamespace(
        repo=repo, base=base, tip=tip, patch=patch, manifest=manifest
    )


def make_rom_sha1sums_case(case_dir, pass_name, extra_manifest=()):
    repo, base = make_base_repo(case_dir)
    (repo / "rom" / "SHA1SUMS").write_text(
        f"{'0' * 40}  ristar.md\n", encoding="utf-8"
    )
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", "rom/SHA1SUMS")
    git(repo, "commit", "-q", "-m", "Update checksums")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        pass_name,
        base,
        [(str(patch), sha256_file(patch))],
        extra=extra_manifest,
    )
    return SimpleNamespace(
        repo=repo, base=base, tip=tip, patch=patch, manifest=manifest
    )


def case_harness_rom_sha1sums_missing(case_dir):
    case = make_rom_sha1sums_case(case_dir, "harnessromsums")
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(
        result,
        "G8",
        case.repo,
        case.tip,
        expected="harness changed without a harness line: rom/SHA1SUMS",
    )


def case_harness_rom_sha1sums_declared(case_dir):
    case = make_rom_sha1sums_case(
        case_dir,
        "harnessromsumsok",
        extra_manifest=("harness rom/SHA1SUMS",),
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)


def case_harness_dev_missing(case_dir):
    case = make_dev_change_case(case_dir, "harnessdevmissing")
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(
        result,
        "G8",
        case.repo,
        case.tip,
        expected="harness changed without a harness line: dev",
    )


def case_harness_dev_declared(case_dir):
    case = make_dev_change_case(
        case_dir, "harnessdevok", extra_manifest=("harness dev",)
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)


def case_harness_stale(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="harnessstale",
        extra_manifest=("harness dev",),
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G0", case.repo, case.tip, expected="stale")


def case_harness_tests_path_missing(case_dir):
    repo, base = make_base_repo(case_dir)
    check_path = repo / "tests" / "x" / "check.sh"
    check_path.parent.mkdir(parents=True)
    check_path.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
    git(repo, "add", "tests/x/check.sh")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
            "--cached",
        ),
        encoding="utf-8",
    )
    git(repo, "commit", "-q", "-m", "Add check script")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "harnesstests",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(
        result,
        "G8",
        repo,
        tip,
        expected="harness changed without a harness line: tests/x/check.sh",
    )


def make_bootstrap_case(
    case_dir,
    pass_name,
    add_notes_tip=False,
    mutate_tip_gate=None,
    extra_manifest=(),
):
    repo = case_dir / "repo"
    init_repo(repo)
    base = write_base_files(
        repo, files={"notes.txt": "base\n"}, include_gate=False
    )
    tip_gate = current_gate_files()
    if mutate_tip_gate is not None:
        tip_gate = mutate_tip_gate(tip_gate)
    for relative in sorted(tip_gate):
        path = repo / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(tip_gate[relative])
    git(repo, "add", *sorted(tip_gate))
    if add_notes_tip:
        (repo / "notes.txt").write_text("changed\n", encoding="utf-8")
        git(repo, "add", "notes.txt")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
            "--cached",
        ),
        encoding="utf-8",
    )
    git(repo, "commit", "-q", "-m", "Bootstrap gate")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    harness = tuple(f"harness {path}" for path in sorted(tip_gate))
    write_manifest(
        manifest,
        pass_name,
        base,
        [(str(patch), sha256_file(patch))],
        extra=tuple(extra_manifest) + harness,
    )
    return SimpleNamespace(
        repo=repo, base=base, tip=tip, patch=patch, manifest=manifest
    )


def case_bootstrap_accepted(case_dir):
    case = make_bootstrap_case(case_dir, "bootstrapok")
    result = run_gate(
        case.repo, case.base, case.tip, case.manifest, bootstrap=True
    )
    assert_pass(result, case.repo, case.tip, case.manifest)
    require(
        "bootstrap=yes" in result.last,
        "PASS line with bootstrap=yes",
        f"last line {result.last!r}",
    )
    fields = dict(
        part.split("=", 1) for part in result.last.split() if "=" in part
    )
    require(
        "G5" in fields.get("rules", "").split(","),
        "rules= field contains G5",
        f"last line {result.last!r}",
    )


def case_bootstrap_refused(case_dir):
    repo, base = make_base_repo(
        case_dir, files={"mk/landing.mk": "all:\n"}, include_gate=False
    )
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", "hello.txt")
    git(repo, "commit", "-q", "-m", "Feature change")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "bootrefused",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest, bootstrap=True)
    assert_fail(result, "G0", repo, tip, expected="bootstrap refused")


def case_bootstrap_non_gate_path(case_dir):
    case = make_bootstrap_case(case_dir, "bootstrapnon", add_notes_tip=True)
    result = run_gate(
        case.repo, case.base, case.tip, case.manifest, bootstrap=True
    )
    assert_fail(result, "G0", case.repo, case.tip, expected="non-gate path changed")


def case_bootstrap_running_differs(case_dir):
    def mutate(files):
        changed = dict(files)
        changed["tools/landing_gate.py"] = (
            changed["tools/landing_gate.py"] + b"tip_extra = 1\n"
        )
        return changed

    case = make_bootstrap_case(
        case_dir, "bootstrapdiff", mutate_tip_gate=mutate
    )
    result = run_gate(
        case.repo, case.base, case.tip, case.manifest, bootstrap=True
    )
    assert_fail(
        result,
        "G0",
        case.repo,
        case.tip,
        expected="bootstrap: running gate differs from tip",
    )


def case_bootstrap_not_given(case_dir):
    case = make_bootstrap_case(case_dir, "bootstrapmissing")
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G0", case.repo, case.tip, expected="gate code differs")


def case_rules_dir_rejected(case_dir):
    case = make_standard_case(case_dir, pass_name="norulesdir")
    fake_rules = case_dir / "fake-rules"
    fake_rules.mkdir()
    gate_command = [
        sys.executable,
        str(TOOL),
        "--repo",
        str(case.repo),
        "--base",
        str(case.base),
        "--tip",
        str(case.tip),
        "--manifest",
        str(case.manifest),
        "--manifest-sha256",
        sha256_file(case.manifest),
        "--rules-dir",
        str(fake_rules),
    ]
    gate_proc = subprocess.run(
        gate_command,
        cwd=str(ROOT),
        env=clean_environment(),
        capture_output=True,
        text=True,
    )
    require(
        gate_proc.returncode == 2,
        "exit 2 for --rules-dir on landing-gate",
        f"exit {gate_proc.returncode}, stdout={gate_proc.stdout!r}, stderr={gate_proc.stderr!r}",
    )
    gate_lines = [line for line in gate_proc.stdout.splitlines() if line.strip()]
    require(
        bool(gate_lines) and gate_lines[-1].startswith("FAIL:"),
        "landing-gate last line starting FAIL:",
        f"stdout={gate_proc.stdout!r}, stderr={gate_proc.stderr!r}",
    )
    land_dir = case_dir / "land"
    land_dir.mkdir()
    land_case = make_land_case(land_dir, pass_name="norulesdirland")
    land_command = [
        sys.executable,
        str(TOOL),
        "land",
        "--repo",
        str(land_case.repo),
        "--main",
        str(land_case.main),
        "--base",
        str(land_case.base),
        "--tip",
        str(land_case.tip),
        "--manifest",
        str(land_case.manifest),
        "--manifest-sha256",
        sha256_file(land_case.manifest),
        "--rules-dir",
        str(fake_rules),
    ]
    land_proc = subprocess.run(
        land_command,
        cwd=str(ROOT),
        env=clean_environment(),
        capture_output=True,
        text=True,
    )
    require(
        land_proc.returncode == 2,
        "exit 2 for --rules-dir on land",
        f"exit {land_proc.returncode}, stdout={land_proc.stdout!r}, stderr={land_proc.stderr!r}",
    )
    land_lines = [line for line in land_proc.stdout.splitlines() if line.strip()]
    require(
        bool(land_lines) and land_lines[-1].startswith("FAIL:"),
        "land last line starting FAIL:",
        f"stdout={land_proc.stdout!r}, stderr={land_proc.stderr!r}",
    )
    require(
        git_out(land_case.main, "rev-parse", "HEAD") == land_case.base,
        "main HEAD unchanged after rejected --rules-dir",
        git_out(land_case.main, "rev-parse", "HEAD"),
    )


def case_manifest_sha_differs(case_dir):
    case = make_standard_case(case_dir, pass_name="shadiff")
    original = sha256_file(case.manifest)
    case.manifest.write_text(
        case.manifest.read_text(encoding="utf-8") + "# edited\n", encoding="utf-8"
    )
    command = [
        sys.executable,
        str(TOOL),
        "--repo",
        str(case.repo),
        "--base",
        str(case.base),
        "--tip",
        str(case.tip),
        "--manifest",
        str(case.manifest),
        "--manifest-sha256",
        original,
    ]
    proc = subprocess.run(
        command,
        cwd=str(ROOT),
        env=clean_environment(),
        capture_output=True,
        text=True,
    )
    lines = [line for line in proc.stdout.splitlines() if line.strip()]
    result = SimpleNamespace(
        returncode=proc.returncode,
        stdout=proc.stdout,
        stderr=proc.stderr,
        lines=lines,
        last=lines[-1] if lines else "",
    )
    assert_fail(
        result,
        "G0",
        case.repo,
        case.tip,
        expected="manifest sha256 differs from the issued one",
    )


def case_manifest_sha_missing(case_dir):
    case = make_standard_case(case_dir, pass_name="shamissing")
    command = [
        sys.executable,
        str(TOOL),
        "--repo",
        str(case.repo),
        "--base",
        str(case.base),
        "--tip",
        str(case.tip),
        "--manifest",
        str(case.manifest),
    ]
    proc = subprocess.run(
        command,
        cwd=str(ROOT),
        env=clean_environment(),
        capture_output=True,
        text=True,
    )
    require(
        proc.returncode == 2,
        "exit 2 for missing --manifest-sha256",
        f"exit {proc.returncode}, stdout={proc.stdout!r}, stderr={proc.stderr!r}",
    )
    lines = [line for line in proc.stdout.splitlines() if line.strip()]
    require(
        bool(lines) and lines[-1].startswith("FAIL:"),
        "last line starting FAIL:",
        f"stdout={proc.stdout!r}, stderr={proc.stderr!r}",
    )
    land_dir = case_dir / "land"
    land_dir.mkdir()
    land_case = make_land_case(land_dir, pass_name="landshamissing")
    land_command = [
        sys.executable,
        str(TOOL),
        "land",
        "--repo",
        str(land_case.repo),
        "--main",
        str(land_case.main),
        "--base",
        str(land_case.base),
        "--tip",
        str(land_case.tip),
        "--manifest",
        str(land_case.manifest),
    ]
    land_proc = subprocess.run(
        land_command,
        cwd=str(ROOT),
        env=clean_environment(),
        capture_output=True,
        text=True,
    )
    require(
        land_proc.returncode == 2,
        "exit 2 for land missing --manifest-sha256",
        f"exit {land_proc.returncode}, stdout={land_proc.stdout!r}, stderr={land_proc.stderr!r}",
    )
    land_lines = [
        line for line in land_proc.stdout.splitlines() if line.strip()
    ]
    require(
        bool(land_lines) and land_lines[-1].startswith("FAIL:"),
        "land last line starting FAIL:",
        f"stdout={land_proc.stdout!r}, stderr={land_proc.stderr!r}",
    )


def case_private_root_file(case_dir):
    repo, base = make_base_repo(case_dir)
    throwaway_local(repo).write_text("private\n", encoding="utf-8")
    git(repo, "add", "local")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
            "--cached",
        ),
        encoding="utf-8",
    )
    git(repo, "commit", "-q", "-m", "Add local file")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "privateroot",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G4", repo, tip, expected="local")


def case_gitignore_unignore_local(case_dir):
    repo, base = make_base_repo(case_dir)
    (repo / ".gitignore").write_text(
        "/rom/*\n/build/\n/local/*\n!/local/*\n", encoding="utf-8"
    )
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", ".gitignore")
    git(repo, "commit", "-q", "-m", "Change local ignore")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "unignorelocal",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G4", repo, tip, expected="local/")


def case_gitignore_control(case_dir):
    case = make_standard_case(case_dir, pass_name="ignorecontrol")
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)


def case_land_l4b_git_error(case_dir):
    case = make_land_case(case_dir, pass_name="l4berror")
    real_git = shutil.which("git")
    bindir = case_dir / "bin"
    bindir.mkdir()
    wrapper = bindir / "git"
    wrapper.write_text(
        "#!/bin/sh\n"
        f"main='{case.main}'\n"
        "seen_main=0\n"
        "has_diff=0\n"
        "has_norenames=0\n"
        "prev=''\n"
        "for arg in \"$@\"; do\n"
        "  if [ \"$prev\" = \"-C\" ] && [ \"$arg\" = \"$main\" ]; then seen_main=1; fi\n"
        "  if [ \"$arg\" = \"diff\" ]; then has_diff=1; fi\n"
        "  if [ \"$arg\" = \"--no-renames\" ]; then has_norenames=1; fi\n"
        "  prev=\"$arg\"\n"
        "done\n"
        "if [ \"$seen_main\" = 1 ] && [ \"$has_diff\" = 1 ] && [ \"$has_norenames\" = 1 ]; then\n"
        "  echo 'simulated diff failure' >&2\n"
        "  exit 128\n"
        "fi\n"
        f"exec '{real_git}' \"$@\"\n",
        encoding="utf-8",
    )
    wrapper.chmod(0o755)
    env = clean_environment()
    env["PATH"] = str(bindir) + os.pathsep + env.get("PATH", "")
    result = run_land(
        case.repo, case.main, case.base, case.tip, case.manifest, env=env
    )
    require(
        result.returncode == 1,
        "exit status 1 on L4b git error",
        f"exit {result.returncode}, stdout={result.stdout!r}, stderr={result.stderr!r}",
    )
    require(
        result.last.startswith("FAIL: land L4b main_moved=no ")
        and "simulated diff failure" in result.last,
        "FAIL: land L4b main_moved=no with git message",
        f"last line {result.last!r}, stderr={result.stderr!r}",
    )
    require(
        "Traceback" not in result.stderr,
        "no Python traceback",
        f"stderr={result.stderr!r}",
    )
    require(
        git_out(case.main, "rev-parse", "HEAD") == case.base,
        "main HEAD unchanged",
        git_out(case.main, "rev-parse", "HEAD"),
    )


def expected_gate_sha256():
    files = current_gate_files()
    text = "".join(
        f"{path} {hashlib.sha256(files[path]).hexdigest()}\n"
        for path in sorted(files)
    )
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def case_gate_pass_line_sha256(case_dir):
    case = make_standard_case(case_dir, pass_name="gatesha")
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)
    expected = expected_gate_sha256()
    require(
        f"gate_sha256={expected}" in result.last,
        f"PASS line with gate_sha256={expected}",
        f"last line {result.last!r}",
    )


def case_land_log_sha256(case_dir):
    case = make_land_case(case_dir, pass_name="landgatesha")
    result = run_land(case.repo, case.main, case.base, case.tip, case.manifest)
    require(
        result.returncode == 0 and result.last.startswith("PASS: land "),
        "land passes with gate_sha256",
        f"exit {result.returncode}, stdout={result.stdout!r}, stderr={result.stderr!r}",
    )
    expected = expected_gate_sha256()
    require(
        f"gate_sha256={expected}" in result.last,
        f"PASS: land line with gate_sha256={expected}",
        f"last line {result.last!r}",
    )
    log_path = throwaway_local(case.main) / "landing-log.txt"
    log_text = log_path.read_text(encoding="utf-8")
    require(
        f"gate_sha256={expected}" in log_text,
        f"landing log with gate_sha256={expected}",
        f"log={log_text!r}",
    )


def case_g5_poisoned_pyc_ignored(case_dir):
    repo, base = make_base_repo(case_dir)
    rom_bytes = fake_rom_bytes()
    hex_text = " ".join(
        f"0x{value:02x}" for value in rom_bytes[4096 : 4096 + 48]
    )
    (repo / "leak.txt").write_text(hex_text + "\n", encoding="utf-8")
    git(repo, "add", "leak.txt")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
            "--cached",
        ),
        encoding="utf-8",
    )
    git(repo, "commit", "-q", "-m", "Add bytes note")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "poisonedpyc",
        base,
        [(str(patch), sha256_file(patch))],
    )
    scratch_tools = case_dir / "scratch_tools"
    scratch_tools.mkdir()
    shutil.copy2(TOOL, scratch_tools / "landing_gate.py")
    shutil.copytree(REAL_RULES, scratch_tools / "landing_rules")
    rom_path = scratch_tools / "landing_rules" / "rom_data.py"
    stat = rom_path.stat()
    code = compile(
        'def rules(context):\n    return [("G5", [])]\n',
        str(rom_path),
        "exec",
    )
    header = struct.pack(
        "<4sIII",
        importlib.util.MAGIC_NUMBER,
        0,
        int(stat.st_mtime),
        stat.st_size,
    )
    pyc_path = Path(importlib.util.cache_from_source(str(rom_path)))
    pyc_path.parent.mkdir(parents=True, exist_ok=True)
    pyc_path.write_bytes(header + marshal.dumps(code))
    result = run_gate(
        repo,
        base,
        tip,
        manifest,
        tool=scratch_tools / "landing_gate.py",
    )
    assert_fail(result, "G5", repo, tip, expected="leak.txt")


def case_g6_skipme_not_inherited(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="skipme",
        checks=[("check-skip", "^PASS: check-skip n=1$", 60)],
    )
    env = clean_environment()
    env["SKIPME"] = "1"
    result = run_gate(
        case.repo, case.base, case.tip, case.manifest, env=env
    )
    assert_fail(result, "G6", case.repo, case.tip, expected="check-skip")


def case_g6_environment_allowlist(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="checkenv",
        checks=[("check-env", "^PASS: check-env n=1$", 60)],
    )
    env = clean_environment()
    env["BASE"] = "leaked-base"
    env["TIP"] = "leaked-tip"
    env["MANIFEST"] = "leaked-manifest"
    env["MAKEFLAGS"] = "leaked-makeflags"
    result = run_gate(
        case.repo, case.base, case.tip, case.manifest, env=env
    )
    assert_pass(result, case.repo, case.tip, case.manifest)
    log_path = (
        case.repo
        / "build"
        / "landing"
        / case.tip
        / "check-env.log"
    )
    log_lines = log_path.read_text(encoding="utf-8").splitlines()
    for key in ("BASE", "TIP", "MANIFEST", "MAKEFLAGS"):
        require(
            not any(line.startswith(f"{key}=") for line in log_lines),
            f"check environment has no {key}=",
            f"log lines {log_lines!r}",
        )


def case_allow_tree_still_bound(case_dir):
    repo, base = make_base_repo(case_dir, files={"allowed.txt": "original\n"})
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    (repo / "hello.txt").write_text(
        "base\nfeature\nintegrator extra\n", encoding="utf-8"
    )
    (repo / "allowed.txt").write_text("changed\n", encoding="utf-8")
    git(repo, "add", "hello.txt", "allowed.txt")
    git(repo, "commit", "-q", "-m", "Feature and allowed change")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "allowbound",
        base,
        [(str(patch), sha256_file(patch))],
        allow=("allowed.txt",),
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G3", repo, tip, expected="hello.txt")


def case_trailing_space_patch_passes(case_dir):
    repo, base = make_base_repo(case_dir)
    (repo / "hello.txt").write_text(
        "base\nline with trailing space \n", encoding="utf-8"
    )
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", "hello.txt")
    git(repo, "commit", "-q", "-m", "Feature with trailing space")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "trailingspace",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_pass(result, repo, tip, manifest)


def case_land_l4b_ignored_parent(case_dir):
    main = case_dir / "main"
    init_repo(main, branch="main")
    base = write_base_files(main)
    (main / ".gitignore").write_text(
        (main / ".gitignore").read_text(encoding="utf-8") + "/x/\n",
        encoding="utf-8",
    )
    git(main, "add", ".gitignore")
    git(main, "commit", "-q", "-m", "Ignore x folder")
    base = git_out(main, "rev-parse", "HEAD")
    owner_dir = main / "x"
    owner_dir.mkdir()
    owner = owner_dir / "owner.dat"
    owner.write_text("owner\n", encoding="utf-8")
    repo = case_dir / "pass"
    git(main, "worktree", "add", "-q", "-b", "pass", str(repo), base)
    write_ignored_inputs(repo)
    (repo / "x").mkdir()
    (repo / "x" / "new.txt").write_text("new\n", encoding="utf-8")
    git(repo, "add", "-f", "x/new.txt")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
            "--cached",
        ),
        encoding="utf-8",
    )
    git(repo, "commit", "-q", "-m", "Add file in ignored parent")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "l4bparent",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_land(repo, main, base, tip, manifest)
    assert_land_fail(result, "L4b", expected="x exists in main and is not tracked")
    require(
        owner.is_file() and owner.read_text(encoding="utf-8") == "owner\n",
        "owner x/owner.dat preserved",
        f"exists={owner.exists()}",
    )
    require(
        git_out(main, "rev-parse", "HEAD") == base,
        "main HEAD unchanged",
        git_out(main, "rev-parse", "HEAD"),
    )


def case_allow_folder_slash(case_dir):
    repo, base = make_base_repo(case_dir)
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    (repo / "docs").mkdir()
    (repo / "docs" / "x.md").write_text("unlisted\n", encoding="utf-8")
    git(repo, "add", "hello.txt", "docs/x.md")
    git(repo, "commit", "-q", "-m", "Feature and unlisted doc")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "allowfolder",
        base,
        [(str(patch), sha256_file(patch))],
        allow=("docs/",),
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G0", repo, tip, expected="invalid allow path")


def case_allow_colon_magic(case_dir):
    case = make_standard_case(
        case_dir,
        pass_name="allowcolon",
        allow=(":(icase)docs/x.md",),
    )
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G0", case.repo, case.tip, expected="invalid allow path")


def case_allow_exact_file_control(case_dir):
    case = make_extra_file_case(case_dir, "allowexactfile", allow=("extra.txt",))
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)


def case_allow_star(case_dir):
    case = make_extra_file_case(case_dir, "allowstar", allow=("*",))
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_fail(result, "G0", case.repo, case.tip, expected="allow")


def case_allow_glob_prefix(case_dir):
    repo, base = make_base_repo(case_dir, files={"temp.txt": "original\n"})
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    (repo / "temp.txt").write_text("changed\n", encoding="utf-8")
    git(repo, "add", "hello.txt", "temp.txt")
    git(repo, "commit", "-q", "-m", "Feature change and temp")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "allowglob",
        base,
        [(str(patch), sha256_file(patch))],
        allow=("t*",),
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G0", repo, tip, expected="allow")


def case_allow_exact_notes(case_dir):
    repo, base = make_base_repo(case_dir, files={"notes.txt": "original\n"})
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    (repo / "notes.txt").write_text("changed\n", encoding="utf-8")
    git(repo, "add", "hello.txt", "notes.txt")
    git(repo, "commit", "-q", "-m", "Feature change and notes")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "allowexact",
        base,
        [(str(patch), sha256_file(patch))],
        allow=("notes.txt",),
    )
    result = run_gate(repo, base, tip, manifest)
    assert_pass(result, repo, tip, manifest)


def case_content_not_bound(case_dir):
    repo, base = make_base_repo(case_dir)
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    (repo / "hello.txt").write_text(
        "base\nfeature\nintegrator extra\n", encoding="utf-8"
    )
    git(repo, "add", "hello.txt")
    git(repo, "commit", "-q", "-m", "Feature change")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "content",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G3", repo, tip, expected="hello.txt")


def case_exec_bit_changed(case_dir):
    repo, base = make_base_repo(case_dir)
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    (repo / "hello.txt").chmod(0o755)
    git(repo, "add", "hello.txt")
    git(repo, "commit", "-q", "-m", "Feature change")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "execbit",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_fail(result, "G3", repo, tip)


def case_patch_space_name(case_dir):
    repo, base = make_base_repo(case_dir)
    (repo / "my notes.txt").write_text("new file\n", encoding="utf-8")
    git(repo, "add", "my notes.txt")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff",
            "--cached",
        ),
        encoding="utf-8",
    )
    git(repo, "commit", "-q", "-m", "Add notes file")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "space",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_pass(result, repo, tip, manifest)


def case_patch_mnemonic_prefix(case_dir):
    repo, base = make_base_repo(case_dir)
    (repo / "hello.txt").write_text("base\nfeature\n", encoding="utf-8")
    patch = case_dir / "change.patch"
    patch.write_text(
        git_patch(
            repo,
            "-c",
            "diff.mnemonicPrefix=true",
            "-c",
            "diff.noprefix=false",
            "diff",
        ),
        encoding="utf-8",
    )
    git(repo, "add", "hello.txt")
    git(repo, "commit", "-q", "-m", "Feature change")
    tip = git_out(repo, "rev-parse", "HEAD")
    manifest = case_dir / "manifest.txt"
    write_manifest(
        manifest,
        "mnemonic",
        base,
        [(str(patch), sha256_file(patch))],
    )
    result = run_gate(repo, base, tip, manifest)
    assert_pass(result, repo, tip, manifest)


def case_throwaway_local_guard(case_dir):
    for refused in (ROOT, Path("/"), WORK):
        resolved = Path(refused).resolve()
        try:
            throwaway_local(refused)
        except ValueError as exc:
            require(
                str(resolved) in str(exc),
                f"throwaway_local({resolved}) names the path in its error",
                str(exc),
            )
        else:
            raise CaseError(
                f"throwaway_local({resolved}) raises ValueError",
                "returned a path",
            )
    require(
        throwaway_local(case_dir) == Path(case_dir).resolve() / "local",
        "throwaway_local(case directory) returns its local directory",
        throwaway_local(case_dir),
    )


def case_throwaway_local_root_rebind(case_dir):
    lines = Path(__file__).read_text(encoding="utf-8").splitlines()
    tree = ast.parse("\n".join(lines))
    node = next(
        item
        for item in tree.body
        if isinstance(item, ast.FunctionDef) and item.name == "throwaway_local"
    )
    source = "\n".join(lines[node.lineno - 1 : node.end_lineno]) + "\n"
    namespace = {
        "Path": Path,
        "__file__": str(Path(__file__).resolve()),
        "WORK": ROOT.parent,
    }
    exec(compile(source, "<throwaway_local>", "exec"), namespace)
    namespace["WORK"] = ROOT.parent
    try:
        namespace["throwaway_local"](ROOT)
    except ValueError:
        return
    raise CaseError(
        "rebinding WORK does not widen throwaway_local",
        "throwaway_local(ROOT) returned a path",
    )


def case_throwaway_local_symlink_escape(case_dir):
    outside = ROOT / "build" / "work" / "outside-local-guard"
    outside.mkdir(parents=True, exist_ok=True)
    link = case_dir / "local"
    if link.exists() or link.is_symlink():
        link.unlink()
    link.symlink_to(outside, target_is_directory=True)
    try:
        try:
            throwaway_local(case_dir)
        except ValueError:
            return
        raise CaseError(
            "throwaway_local follows a local symlink outside the scratch root",
            "returned a path",
        )
    finally:
        link.unlink()


def case_g3_git_index_ignored(case_dir):
    case = make_standard_case(case_dir, pass_name="gitindex")
    other_index = case_dir / "other-index"
    env = clean_environment()
    env["GIT_INDEX_FILE"] = str(other_index)
    subprocess.run(
        ["git", "-C", str(case.repo), "read-tree", "--empty"],
        env=env,
        check=True,
        capture_output=True,
        text=True,
    )
    result = run_gate(
        case.repo, case.base, case.tip, case.manifest, env=env
    )
    assert_pass(result, case.repo, case.tip, case.manifest)


def case_repo_fsmonitor_ignored(case_dir):
    case = make_standard_case(case_dir, pass_name="repofsmonitor")
    marker = case_dir / "repo-fsmonitor-marker"
    script = case_dir / "repo-fsmonitor.sh"
    script.write_text(
        "#!/bin/sh\n"
        f"echo ran > '{marker}'\n"
        "exit 0\n",
        encoding="utf-8",
    )
    script.chmod(0o755)
    git(case.repo, "config", "core.fsmonitor", str(script))
    result = run_gate(case.repo, case.base, case.tip, case.manifest)
    assert_pass(result, case.repo, case.tip, case.manifest)
    require(
        not marker.exists(),
        "repository-local fsmonitor did not run (no marker)",
        f"found {marker}",
    )


CASES = [
    (1, "clean-pass", case_clean),
    (2, "unlisted-file", case_unlisted_file),
    (3, "allowed-file", case_allowed_file),
    (4, "not-descendant", case_not_descendant),
    (5, "tip-equals-base", case_tip_equals_base),
    (6, "dirty-tree", case_dirty_tree),
    (7, "head-not-tip", case_head_not_tip),
    (8, "private-tracked", case_private_tracked),
    (9, "gitignore-build", case_gitignore_build),
    (10, "coauthored-message", case_coauthored_message),
    (11, "commit-message-words", case_message_words),
    (12, "merge-commit", case_merge_commit),
    (13, "patch-hash", case_patch_hash),
    (14, "manifest-base", case_manifest_base),
    (15, "unknown-directive", case_unknown_directive),
    (16, "rule-modules", case_rule_modules),
    (17, "no-ok-on-fail", case_no_ok_on_fail),
    (18, "check-pass", case_check_pass),
    (19, "check-bad", case_check_bad),
    (20, "check-liar", case_check_liar),
    (21, "check-mismatch", case_check_mismatch),
    (22, "check-quiet", case_check_quiet),
    (23, "check-dirty", case_check_dirty),
    (24, "check-timeout", case_check_timeout),
    (25, "no-check-line", case_no_check_line),
    (26, "g6-not-run", case_g6_not_run),
    (27, "invalid-check-regex", case_invalid_check_regex),
    (28, "land-clean", case_land_clean),
    (29, "land-gate-fails", case_land_gate_fails),
    (30, "land-main-moved", case_land_main_moved),
    (31, "land-main-dirty", case_land_main_dirty),
    (32, "land-main-untracked", case_land_main_untracked),
    (33, "land-main-branch", case_land_main_branch),
    (34, "land-l1", case_land_l1),
    (35, "source-scan", case_source_scan),
    (36, "real-rules-g5", case_real_rules_g5),
    (37, "content-not-bound", case_content_not_bound),
    (38, "exec-bit-changed", case_exec_bit_changed),
    (39, "patch-space-name", case_patch_space_name),
    (40, "patch-mnemonic-prefix", case_patch_mnemonic_prefix),
    (41, "allow-star", case_allow_star),
    (42, "allow-glob-prefix", case_allow_glob_prefix),
    (43, "allow-exact-notes", case_allow_exact_notes),
    (44, "private-root-file", case_private_root_file),
    (45, "gitignore-unignore-local", case_gitignore_unignore_local),
    (46, "gitignore-control", case_gitignore_control),
    (47, "manifest-sha-differs", case_manifest_sha_differs),
    (48, "manifest-sha-missing", case_manifest_sha_missing),
    (49, "rules-dir-rejected", case_rules_dir_rejected),
    (50, "gate-code-tip-changed", case_gate_code_tip_changed),
    (51, "gate-code-base-missing-module", case_gate_code_base_missing_module),
    (52, "gate-code-running-missing-module", case_gate_code_running_missing_module),
    (53, "gate-code-clean", case_gate_code_clean),
    (54, "bootstrap-accepted", case_bootstrap_accepted),
    (55, "bootstrap-refused", case_bootstrap_refused),
    (56, "bootstrap-non-gate-path", case_bootstrap_non_gate_path),
    (57, "bootstrap-running-differs", case_bootstrap_running_differs),
    (58, "bootstrap-not-given", case_bootstrap_not_given),
    (59, "harness-dev-missing", case_harness_dev_missing),
    (60, "harness-dev-declared", case_harness_dev_declared),
    (61, "harness-stale", case_harness_stale),
    (62, "harness-tests-path-missing", case_harness_tests_path_missing),
    (63, "land-l4b-local-file", case_land_l4b_local_file),
    (64, "land-l4b-rom-file", case_land_l4b_rom_file),
    (65, "land-l4b-result-symlink", case_land_l4b_result_symlink),
    (66, "land-l4b-control-docs", case_land_l4b_control_docs),
    (67, "g2-show-untracked-no", case_g2_show_untracked_no),
    (68, "check-target-escaped", case_check_target_escaped),
    (69, "check-expect-empty", case_check_expect_empty),
    (70, "check-expect-other-target", case_check_expect_other_target),
    (71, "check-pattern-valid", case_check_pattern_valid),
    (72, "check-missing-timeout", case_check_missing_timeout),
    (73, "check-makeflags-cleared", case_check_makeflags_cleared),
    (74, "check-bg-process-killed", case_check_bg_process_killed),
    (75, "land-main-subdir", case_land_main_subdir),
    (76, "land-hooks-disabled", case_land_hooks_disabled),
    (77, "land-post-merge-log-fail", case_land_post_merge_log_fail),
    (78, "land-premerge-main-moved-no", case_land_premerge_main_moved_no),
    (79, "g7-always-refused-messages", case_g7_always_refused_messages),
    (80, "g7-double-space-phrase", case_g7_double_space_phrase),
    (81, "g7-author-identity", case_g7_author_identity),
    (82, "g7-versioned-allowed-messages", case_g7_versioned_allowed_messages),
    (83, "unlisted-file-deleted", case_unlisted_file_deleted),
    (84, "land-main-moves-during-g6", case_land_main_moves_during_g6),
    (85, "allow-folder-slash", case_allow_folder_slash),
    (86, "allow-colon-magic", case_allow_colon_magic),
    (87, "allow-exact-file-control", case_allow_exact_file_control),
    (88, "allow-tree-still-bound", case_allow_tree_still_bound),
    (89, "trailing-space-patch-passes", case_trailing_space_patch_passes),
    (90, "land-l4b-ignored-parent", case_land_l4b_ignored_parent),
    (91, "land-l4b-git-error", case_land_l4b_git_error),
    (92, "harness-rom-sha1sums-missing", case_harness_rom_sha1sums_missing),
    (93, "harness-rom-sha1sums-declared", case_harness_rom_sha1sums_declared),
    (94, "g7-bare-model-names-refused", case_g7_bare_model_names_refused),
    (95, "g7-audio-codec-allowed", case_g7_audio_codec_allowed),
    (96, "gate-pass-line-sha256", case_gate_pass_line_sha256),
    (97, "land-log-sha256", case_land_log_sha256),
    (98, "g6-skipme-not-inherited", case_g6_skipme_not_inherited),
    (99, "g6-environment-allowlist", case_g6_environment_allowlist),
    (100, "g5-poisoned-pyc-ignored", case_g5_poisoned_pyc_ignored),
    (101, "g7-name-digit-refused", case_g7_name_digit_refused),
    (102, "g7-plural-name-allowed", case_g7_plural_name_allowed),
    (103, "git-environment-dropped", case_git_environment_dropped),
    (104, "harness-gitattributes-missing", case_harness_gitattributes_missing),
    (105, "harness-rom-scan-tree-missing", case_harness_rom_scan_tree_missing),
    (106, "allow-folder-noslash", case_allow_folder_noslash),
    (107, "allow-non-ascii-path", case_allow_non_ascii_path),
    (108, "throwaway-local-guard", case_throwaway_local_guard),
    (109, "g3-git-index-ignored", case_g3_git_index_ignored),
    (110, "repo-fsmonitor-ignored", case_repo_fsmonitor_ignored),
    (111, "throwaway-local-root-rebind", case_throwaway_local_root_rebind),
    (112, "throwaway-local-symlink-escape", case_throwaway_local_symlink_escape),
]


def main():
    if WORK.exists():
        shutil.rmtree(WORK)
    WORK.mkdir(parents=True)
    failure = None
    try:
        for number, name, function in CASES:
            case_dir = WORK / f"case-{number:02d}-{name}"
            case_dir.mkdir(parents=True)
            try:
                function(case_dir)
            except CaseError as exc:
                failure = CaseFailure(number, exc.expected, exc.happened)
                break
            except Exception as exc:
                failure = CaseFailure(
                    number,
                    "case completed without error",
                    f"{type(exc).__name__}: {exc}",
                )
                break
            print(f"case {number} {name}: ok", flush=True)
    finally:
        shutil.rmtree(WORK, ignore_errors=True)
    if failure is not None:
        print(
            f"FAIL: check-landing-gate case={failure.number} expected {failure.expected}; "
            f"happened {failure.happened}"
        )
        return 1
    print(f"PASS: check-landing-gate cases={len(CASES)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
