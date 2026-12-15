#!/usr/bin/env python3
import argparse
import hashlib
import os
import re
import signal
import subprocess
import sys
import tempfile
import types
from datetime import datetime, timezone
from pathlib import Path

COMMIT_RE = re.compile(r"^[0-9a-f]{40}$")
SHA256_RE = re.compile(r"^[0-9a-fA-F]{64}$")
CHECK_RE = re.compile(r"^check\s+(\S+)\s+expect=(.*?)(?:\s+timeout=([0-9]+))?$")
CHECK_TARGET_RE = re.compile(r"^[a-z0-9][a-z0-9-]*$")
FORBIDDEN_PHRASES = ("co-authored-by", "generated with", "signed-off-by")
FORBIDDEN_WORDS_RE = re.compile(
    r"noreply@anthropic\.com"
    r"|\U0001F916"
    r"|\b(?:claude|deepseek|anthropic|openai|chatgpt|codex|copilot|llm"
    r"|opus|sonnet|haiku|fable|gemini|grok|llama|mistral)(?![a-z])"
    r"|\bo[1-9]\b"
    r"|\bgpt(?:-?\d+)?\b",
    re.IGNORECASE,
)
PRIVATE_PREFIXES = ("rom/", "build/", "local/")
REQUIRED_RULES = ("G0", "G1", "G2", "G3", "G4", "G5", "G6", "G7", "G8")
HARNESS_EXACT = (
    "dev",
    "play",
    "Makefile",
    "flake.nix",
    "flake.lock",
    ".gitignore",
    "rom/SHA1SUMS",
    ".gitattributes",
    ".gitmodules",
    "tools/rom_scan_tree.py",
)
HARNESS_PREFIXES = ("mk/", "tests/", "oracle/", "tools/landing")


class GitError(RuntimeError):
    pass


class Check:
    def __init__(self, target, expect, timeout):
        self.target = target
        self.expect = expect
        self.timeout = timeout


class Manifest:
    def __init__(self):
        self.pass_name = None
        self.base = None
        self.patches = []
        self.allow = []
        self.harness = []
        self.checks = []


class ParsedManifest:
    def __init__(self):
        self.manifest = Manifest()
        self.patch_entries = []
        self.errors = []
        self.sha256 = None


class GateResult:
    def __init__(self):
        self.returncode = 1
        self.pass_name = "unknown"
        self.resolved_base = None
        self.resolved_tip = None
        self.manifest_sha256 = None
        self.commit_count = 0
        self.check_count = 0
        self.check_records = []
        self.bootstrap = False
        self.gate_sha256 = None


class Context:
    def __init__(self, repo, base, tip, manifest):
        self.repo = repo
        self.base = base
        self.tip = tip
        self.manifest = manifest

    def git(self, *args):
        return run_git(self.repo, args).stdout


def git_environment():
    env = {
        key: value
        for key, value in os.environ.items()
        if not key.startswith("GIT_")
    }
    env["GIT_OPTIONAL_LOCKS"] = "0"
    return env


def run_git(repo, args, check=True, env=None, input_text=None):
    if env is None:
        env = git_environment()
    proc = subprocess.run(
        ["git", "-C", str(repo), "-c", "core.fsmonitor=false", *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        env=env,
        input=input_text,
    )
    if check and proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip() or f"exit status {proc.returncode}"
        raise GitError(f"git {' '.join(args)}: {detail}")
    return proc


def git_show_raw(repo, rev, path):
    proc = subprocess.run(
        ["git", "-C", str(repo), "show", f"{rev}:{path}"],
        capture_output=True,
        env=git_environment(),
    )
    if proc.returncode != 0:
        return None
    return proc.stdout


_RUNNING_GATE_FILES = None


def running_gate_files():
    global _RUNNING_GATE_FILES
    if _RUNNING_GATE_FILES is not None:
        return _RUNNING_GATE_FILES
    gate_file = Path(__file__).resolve()
    files = {"tools/landing_gate.py": gate_file.read_bytes()}
    rules_path = gate_file.parent / "landing_rules"
    if rules_path.is_dir():
        for path in sorted(rules_path.glob("*.py")):
            if path.is_file():
                files[f"tools/landing_rules/{path.name}"] = path.read_bytes()
    _RUNNING_GATE_FILES = files
    return files


def gate_sha256():
    files = running_gate_files()
    text = "".join(
        f"{path} {hashlib.sha256(files[path]).hexdigest()}\n"
        for path in sorted(files)
    )
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def commit_gate_paths(repo, rev):
    proc = run_git(
        repo,
        [
            "ls-tree",
            "-r",
            "--name-only",
            "-z",
            rev,
            "--",
            "tools/landing_gate.py",
            "tools/landing_rules",
        ],
        check=False,
    )
    if proc.returncode != 0:
        return set()
    paths = {path for path in proc.stdout.split("\0") if path}
    return {
        path
        for path in paths
        if path == "tools/landing_gate.py"
        or (path.startswith("tools/landing_rules/") and path.endswith(".py"))
    }


def gate_code_failures(repo, base):
    failures = []
    running = running_gate_files()
    base_paths = commit_gate_paths(repo, base)
    for path in sorted(set(running) | base_paths):
        if path not in running or path not in base_paths:
            failures.append(f"gate code differs from BASE: {path}")
            continue
        base_bytes = git_show_raw(repo, base, path)
        if (
            base_bytes is None
            or hashlib.sha256(base_bytes).hexdigest()
            != hashlib.sha256(running[path]).hexdigest()
        ):
            failures.append(f"gate code differs from BASE: {path}")
    return failures


def bootstrap_refusal_failure(repo, base):
    proc = run_git(
        repo,
        ["ls-tree", "-r", "--name-only", "-z", base],
        check=False,
    )
    if proc.returncode != 0:
        return None
    for path in sorted(path for path in proc.stdout.split("\0") if path):
        if (
            path == "tools/landing_gate.py"
            or path.startswith("tools/landing_rules/")
            or path.startswith("tests/landing_gate/")
            or path in ("mk/landing.mk", "mk/landing_rom.mk")
        ):
            return f"bootstrap refused: gate file exists at BASE: {path}"
    return None


def bootstrap_tip_failures(repo, tip):
    failures = []
    running = running_gate_files()
    tip_paths = commit_gate_paths(repo, tip)
    for path in sorted(set(running) | tip_paths):
        if path not in running or path not in tip_paths:
            failures.append(f"bootstrap: running gate differs from tip: {path}")
            continue
        tip_bytes = git_show_raw(repo, tip, path)
        if (
            tip_bytes is None
            or hashlib.sha256(tip_bytes).hexdigest()
            != hashlib.sha256(running[path]).hexdigest()
        ):
            failures.append(f"bootstrap: running gate differs from tip: {path}")
    return failures


def bootstrap_changed_failures(repo, base, tip):
    proc = run_git(
        repo,
        ["diff", "--name-only", "-z", "--no-renames", base, tip],
        check=False,
    )
    if proc.returncode != 0:
        return []
    failures = []
    for path in (path for path in proc.stdout.split("\0") if path):
        if (
            path == "tools/landing_gate.py"
            or path.startswith("tools/landing_rules/")
            or path.startswith("tests/landing_gate/")
            or path in ("mk/landing.mk", "mk/landing_rom.mk")
        ):
            continue
        failures.append(f"bootstrap: non-gate path changed: {path}")
    return failures


def resolve_commit(repo, rev):
    try:
        out = run_git(repo, ["rev-parse", "--verify", f"{rev}^{{commit}}"]).stdout.strip()
    except Exception as exc:
        return None, str(exc)
    if not COMMIT_RE.fullmatch(out):
        return None, f"unexpected revision {out!r}"
    return out, None


def parse_manifest(path):
    parsed = ParsedManifest()
    manifest = parsed.manifest
    try:
        raw = Path(path).read_bytes()
    except OSError as exc:
        parsed.errors.append(f"cannot read manifest {path}: {exc}")
        return parsed
    parsed.sha256 = hashlib.sha256(raw).hexdigest()
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as exc:
        parsed.errors.append(f"manifest is not valid UTF-8: {exc}")
        text = raw.decode("utf-8", errors="replace")

    seen_pass = False
    seen_base = False
    for lineno, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        parts = stripped.split()
        word = parts[0]
        if word == "pass":
            if len(parts) != 2:
                parsed.errors.append(f"line {lineno}: malformed pass line")
            elif seen_pass:
                parsed.errors.append(f"line {lineno}: duplicate pass line")
            else:
                seen_pass = True
                manifest.pass_name = parts[1]
        elif word == "base":
            if len(parts) != 2 or not COMMIT_RE.fullmatch(parts[1]):
                parsed.errors.append(f"line {lineno}: malformed base line")
            elif seen_base:
                parsed.errors.append(f"line {lineno}: duplicate base line")
            else:
                seen_base = True
                manifest.base = parts[1]
        elif word == "patch":
            if (
                len(parts) != 3
                or not parts[2].startswith("sha256=")
                or not SHA256_RE.fullmatch(parts[2][7:])
            ):
                parsed.errors.append(f"line {lineno}: malformed patch line")
            else:
                patch_path = parts[1]
                digest = parts[2][7:].lower()
                manifest.patches.append(patch_path)
                parsed.patch_entries.append((patch_path, digest))
        elif word == "allow":
            if len(parts) != 2:
                parsed.errors.append(f"line {lineno}: malformed allow line")
            else:
                allowed = parts[1]
                if (
                    any(ch in allowed for ch in "*?[")
                    or allowed.startswith("/")
                    or allowed.startswith(":")
                    or allowed.endswith("/")
                    or ".." in allowed
                ):
                    parsed.errors.append(f"line {lineno}: invalid allow path {allowed!r}")
                else:
                    manifest.allow.append(allowed)
        elif word == "harness":
            if len(parts) != 2:
                parsed.errors.append(f"line {lineno}: malformed harness line")
            else:
                declared = parts[1]
                if (
                    any(ch in declared for ch in "*?[")
                    or declared.startswith("/")
                    or ".." in declared
                ):
                    parsed.errors.append(
                        f"line {lineno}: invalid harness path {declared!r}"
                    )
                else:
                    manifest.harness.append(declared)
        elif word == "check":
            match = CHECK_RE.match(stripped)
            if match is None:
                parsed.errors.append(f"line {lineno}: malformed check line")
            else:
                timeout = (
                    int(match.group(3)) if match.group(3) is not None else None
                )
                manifest.checks.append(Check(match.group(1), match.group(2), timeout))
        else:
            parsed.errors.append(f"line {lineno}: unknown directive {word!r}")
    if not seen_pass:
        parsed.errors.append("missing pass line")
    if not seen_base:
        parsed.errors.append("missing base line")
    return parsed


def rule_g0(parsed, base_arg, resolved_base, resolved_base_error, manifest_sha256=None):
    failures = list(parsed.errors)
    if parsed.sha256 is not None and (manifest_sha256 or "").lower() != parsed.sha256:
        failures.append("manifest sha256 differs from the issued one")
    for check in parsed.manifest.checks:
        if CHECK_TARGET_RE.fullmatch(check.target) is None:
            failures.append(f"check {check.target}: invalid check target")
        prefix = f"^PASS: {check.target}"
        if not check.expect.startswith(prefix):
            failures.append(
                f"check {check.target}: expect {check.expect!r} must start with {prefix!r}"
            )
        if check.timeout is None:
            failures.append(f"check {check.target}: timeout is required")
        elif not 1 <= check.timeout <= 14400:
            failures.append(
                f"check {check.target}: timeout {check.timeout} must be between 1 and 14400"
            )
        try:
            re.compile(check.expect)
        except re.error as exc:
            failures.append(
                f"check {check.target}: invalid regular expression {check.expect!r}: {exc}"
            )
    for patch_path, expected in parsed.patch_entries:
        path = Path(patch_path)
        if not path.exists():
            failures.append(f"patch file does not exist: {patch_path}")
            continue
        if not path.is_file():
            failures.append(f"patch path is not a file: {patch_path}")
            continue
        try:
            data = path.read_bytes()
        except OSError as exc:
            failures.append(f"cannot read patch {patch_path}: {exc}")
            continue
        actual = hashlib.sha256(data).hexdigest()
        if actual != expected:
            failures.append(
                f"patch {patch_path} sha256 mismatch: expected {expected} got {actual}"
            )
    if resolved_base is None:
        failures.append(f"cannot resolve --base {base_arg}: {resolved_base_error}")
    elif parsed.manifest.base is not None and parsed.manifest.base != resolved_base:
        failures.append(
            f"manifest base {parsed.manifest.base} differs from resolved --base {resolved_base}"
        )
    return failures


def rule_g1(context, resolved_base, resolved_tip, base_arg, tip_arg, base_error, tip_error):
    failures = []
    if resolved_base is None:
        failures.append(f"cannot resolve base {base_arg}: {base_error}")
    if resolved_tip is None:
        failures.append(f"cannot resolve tip {tip_arg}: {tip_error}")
    if failures:
        return failures
    try:
        proc = run_git(
            context.repo,
            ["merge-base", "--is-ancestor", resolved_base, resolved_tip],
            check=False,
        )
    except Exception as exc:
        failures.append(f"git merge-base failed: {exc}")
        proc = None
    if proc is not None and proc.returncode == 1:
        failures.append(
            f"base {resolved_base[:12]} is not an ancestor of tip {resolved_tip[:12]}"
        )
    elif proc is not None and proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip() or f"exit status {proc.returncode}"
        failures.append(f"git merge-base failed: {detail}")
    if resolved_base == resolved_tip:
        failures.append(f"tip equals base {resolved_base[:12]}")
    return failures


def rule_g2(context, resolved_tip, tip_error):
    failures = []
    try:
        status = context.git("status", "--porcelain", "--untracked-files=all")
        if status.strip():
            entries = "; ".join(line for line in status.splitlines() if line.strip())
            failures.append(f"working tree is not clean: {entries}")
    except Exception as exc:
        failures.append(f"git status failed: {exc}")
    if resolved_tip is None:
        failures.append(f"cannot resolve tip: {tip_error}")
    else:
        try:
            head = context.git("rev-parse", "--verify", "HEAD^{commit}").strip()
            if head != resolved_tip:
                failures.append(f"HEAD {head[:12]} is not the tip {resolved_tip[:12]}")
        except Exception as exc:
            failures.append(f"cannot resolve HEAD: {exc}")
    return failures


def compare_patched_tree(context, index_path):
    failures = []
    env = git_environment()
    env["GIT_INDEX_FILE"] = str(index_path)
    try:
        run_git(context.repo, ["read-tree", context.base], env=env)
    except Exception as exc:
        failures.append(f"cannot read base tree into temporary index: {exc}")
        return failures
    for patch_path in context.manifest.patches:
        patch_file = Path(patch_path).resolve()
        proc = run_git(
            context.repo,
            ["apply", "--cached", "--whitespace=nowarn", str(patch_file)],
            check=False,
            env=env,
        )
        if proc.returncode != 0:
            detail = (proc.stderr or proc.stdout).strip() or f"exit status {proc.returncode}"
            failures.append(f"patch {patch_path} does not apply: {detail}")
            return failures
    for allowed in context.manifest.allow:
        entry = run_git(
            context.repo,
            [
                "--literal-pathspecs",
                "ls-tree",
                "-z",
                "--full-tree",
                context.tip,
                "--",
                allowed,
            ],
            check=False,
            env=env,
        )
        if entry.returncode != 0:
            detail = (entry.stderr or entry.stdout).strip() or f"exit status {entry.returncode}"
            failures.append(f"cannot list allowed path {allowed} from tip: {detail}")
            return failures
        entries = [item for item in entry.stdout.split("\0") if item]
        if not entries:
            proc = run_git(
                context.repo,
                ["update-index", "--remove", "--", allowed],
                check=False,
                env=env,
            )
            if proc.returncode != 0:
                detail = (proc.stderr or proc.stdout).strip() or f"exit status {proc.returncode}"
                failures.append(f"cannot remove allowed path {allowed}: {detail}")
                return failures
            continue
        if len(entries) != 1:
            failures.append(
                f"allowed path {allowed} lists {len(entries)} entries at tip"
            )
            return failures
        meta, sep, listed_path = entries[0].partition("\t")
        meta_parts = meta.split()
        if (
            not sep
            or len(meta_parts) != 3
            or meta_parts[1] == "tree"
            or listed_path != allowed
        ):
            failures.append(
                f"allowed path {allowed} is not exactly one non-tree entry at tip"
            )
            return failures
        index_input = "\n".join(entries) + "\n"
        proc = run_git(
            context.repo,
            ["update-index", "--index-info"],
            check=False,
            env=env,
            input_text=index_input,
        )
        if proc.returncode != 0:
            detail = (proc.stderr or proc.stdout).strip() or f"exit status {proc.returncode}"
            failures.append(f"cannot copy allowed path {allowed} from tip: {detail}")
            return failures
    try:
        tree = run_git(context.repo, ["write-tree"], env=env).stdout.strip()
        tip_tree = run_git(
            context.repo, ["rev-parse", f"{context.tip}^{{tree}}"]
        ).stdout.strip()
    except Exception as exc:
        failures.append(f"cannot compare patched tree: {exc}")
        return failures
    if tree != tip_tree:
        proc = run_git(
            context.repo,
            ["diff", "--stat", tree, tip_tree],
            check=False,
            env=env,
        )
        stat = (proc.stdout or proc.stderr).strip() or "trees differ"
        failures.append(f"patched tree differs from tip tree: {stat}")
    return failures


def rule_g3(context):
    failures = []
    changed = []
    try:
        out = run_git(
            context.repo,
            ["diff", "--name-only", "-z", "--no-renames", context.base, context.tip],
        ).stdout
        changed = [path for path in out.split("\0") if path]
    except Exception as exc:
        failures.append(f"git diff failed: {exc}")
        return failures, changed
    landing_dir = Path(context.repo) / "build" / "landing"
    try:
        landing_dir.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(
            prefix="g3-index-", dir=str(landing_dir)
        ) as temp:
            failures.extend(compare_patched_tree(context, Path(temp) / "index"))
    except OSError as exc:
        failures.append(f"cannot create temporary index: {exc}")
    return failures, changed


def rule_g4(context):
    failures = []
    try:
        out = context.git("ls-tree", "-r", "--name-only", "-z", context.tip)
        paths = [path for path in out.split("\0") if path]
    except Exception as exc:
        failures.append(f"git ls-tree failed: {exc}")
        paths = []
    for path in paths:
        if path == "rom/SHA1SUMS":
            continue
        if path in ("rom", "build", "local") or path.startswith(PRIVATE_PREFIXES):
            failures.append(f"private path is tracked at tip: {path}")
    for directory in ("rom", "build", "local"):
        proc = run_git(
            context.repo,
            ["check-ignore", "--no-index", "-q", f"{directory}/x"],
            check=False,
        )
        if proc.returncode != 0:
            failures.append(f".gitignore at tip does not ignore {directory}/")
    return failures


def is_harness_path(path):
    return path in HARNESS_EXACT or path.startswith(HARNESS_PREFIXES)


def rule_g8(context):
    failures = []
    stale = []
    try:
        out = run_git(
            context.repo,
            ["diff", "--name-only", "-z", "--no-renames", context.base, context.tip],
        ).stdout
        changed = [path for path in out.split("\0") if path]
    except Exception as exc:
        return [f"git diff failed: {exc}"], stale
    declared = set(context.manifest.harness)
    for path in changed:
        if is_harness_path(path) and path not in declared:
            failures.append(f"harness changed without a harness line: {path}")
    for path in context.manifest.harness:
        if path not in changed:
            stale.append(f"stale harness declaration: {path}")
    return failures, stale


def normalize_phrase_text(text):
    return " ".join(text.replace("-", " ").split()).lower()


def forbidden_phrase_terms(text):
    collapsed = normalize_phrase_text(text)
    terms = []
    for phrase in FORBIDDEN_PHRASES:
        if normalize_phrase_text(phrase) in collapsed:
            terms.append(phrase)
    return terms


def forbidden_word_terms(text):
    terms = [match.group(0).lower() for match in FORBIDDEN_WORDS_RE.finditer(text)]
    return sorted(set(terms))


def g7_text_failures(label, short, text):
    failures = []
    for phrase in forbidden_phrase_terms(text):
        failures.append(
            f"commit {short} {label} contains forbidden phrase {phrase!r}"
        )
    for word in forbidden_word_terms(text):
        failures.append(f"commit {short} {label} contains forbidden word {word!r}")
    return failures


def g7_commit_failures(repo, commit):
    failures = []
    short = commit[:12]
    try:
        parents = run_git(
            repo, ["rev-list", "--parents", "-n", "1", commit]
        ).stdout.split()[1:]
    except Exception as exc:
        failures.append(f"cannot read parents of commit {short}: {exc}")
        parents = []
    if len(parents) > 1:
        failures.append(f"merge commit {short} has {len(parents)} parents")
    try:
        message = run_git(repo, ["show", "-s", "--format=%B", commit]).stdout
        identity = run_git(
            repo, ["show", "-s", "--format=%an %ae %cn %ce", commit]
        ).stdout
    except Exception as exc:
        failures.append(f"cannot read message of commit {short}: {exc}")
        return failures
    failures.extend(g7_text_failures("message", short, message))
    failures.extend(g7_text_failures("identity", short, identity))
    return failures


def rule_g7(context):
    failures = []
    try:
        out = context.git("rev-list", "--parents", f"{context.base}..{context.tip}")
    except Exception as exc:
        return [f"git rev-list failed: {exc}"], []
    commits = [line.split() for line in out.splitlines() if line.strip()]
    for parts in commits:
        failures.extend(g7_commit_failures(context.repo, parts[0]))
    return failures, len(commits)


def run_rule_modules(context):
    failures = []
    rule_ids = []
    gate_root = Path(__file__).resolve().parent.parent
    directory = Path(__file__).resolve().parent / "landing_rules"
    if not directory.is_dir():
        return [("landing_rules", f"rules directory does not exist: {directory}")], rule_ids
    files = running_gate_files()
    rule_files = sorted(
        (path, source)
        for path, source in files.items()
        if path.startswith("tools/landing_rules/")
        and path.endswith(".py")
        and not path.endswith("/__init__.py")
    )
    for index, (path, source_bytes) in enumerate(rule_files):
        module_name = Path(path).stem
        disk_path = gate_root / path
        try:
            module = types.ModuleType(f"_landing_rule_{index}_{module_name}")
            module.__file__ = str(disk_path)
            code = compile(source_bytes, str(disk_path), "exec")
            exec(code, module.__dict__)
            if not hasattr(module, "rules") or not callable(module.rules):
                raise AttributeError("module has no callable rules(context)")
            result = module.rules(context)
            if not isinstance(result, (list, tuple)):
                raise TypeError("rules(context) did not return a list of pairs")
            checked = []
            for entry in result:
                if not isinstance(entry, (list, tuple)) or len(entry) != 2:
                    raise TypeError("rules(context) returned a malformed pair")
                rule_id, rule_failures = entry
                if not isinstance(rule_id, str) or not rule_id:
                    raise TypeError("rule id must be a non-empty string")
                if not isinstance(rule_failures, (list, tuple)) or any(
                    not isinstance(item, str) for item in rule_failures
                ):
                    raise TypeError(f"failures of {rule_id} must be a list of strings")
                checked.append((rule_id, list(rule_failures)))
            for rule_id, rule_failures in checked:
                rule_ids.append(rule_id)
                failures.extend((rule_id, item) for item in rule_failures)
        except BaseException as exc:
            text = " ".join(str(exc).splitlines()) or type(exc).__name__
            failures.append((module_name, f"error {text}"))
            rule_ids.append(module_name)
    return failures, rule_ids


def unique_ids(ids):
    seen = set()
    ordered = []
    for rule_id in ids:
        if rule_id not in seen:
            seen.add(rule_id)
            ordered.append(rule_id)
    return ordered


def clean_detail(detail):
    return " ".join(str(detail).splitlines())


CHECK_ENV_KEYS = (
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "TERM",
    "TMPDIR",
    "XDG_RUNTIME_DIR",
)


def check_environment():
    env = {}
    for key in CHECK_ENV_KEYS:
        if key in os.environ:
            env[key] = os.environ[key]
    return env


def run_g6(context, resolved_tip):
    failures = []
    records = []
    checks = context.manifest.checks
    if not checks:
        failures.append("manifest lists no check")
        return failures, records
    for check in checks:
        log_path = (
            Path(context.repo)
            / "build"
            / "landing"
            / f"{resolved_tip}"
            / f"{check.target}.log"
        )
        command = [str(Path(context.repo) / "dev"), check.target]
        output = ""
        timed_out = False
        returncode = None
        try:
            proc = subprocess.Popen(
                command,
                cwd=str(context.repo),
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                encoding="utf-8",
                errors="replace",
                env=check_environment(),
                start_new_session=True,
            )
        except OSError as exc:
            failures.append(f"{check.target}: cannot run {command[0]}: {exc}")
            records.append((check.target, ""))
            continue
        try:
            output, _ = proc.communicate(timeout=check.timeout)
        except subprocess.TimeoutExpired:
            timed_out = True
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except (ProcessLookupError, PermissionError):
                pass
            try:
                output, _ = proc.communicate(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                output, _ = proc.communicate()
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
        returncode = proc.returncode
        output = output or ""
        try:
            log_path.parent.mkdir(parents=True, exist_ok=True)
            log_path.write_text(output, encoding="utf-8")
        except OSError as exc:
            failures.append(f"{check.target}: cannot write log {log_path}: {exc}")
        lines = output.splitlines()
        nonempty = [line for line in lines if line.strip()]
        last = nonempty[-1] if nonempty else ""
        records.append((check.target, last))
        if timed_out:
            failures.append(f"{check.target}: timeout after {check.timeout} s")
            continue
        pattern = re.compile(check.expect)
        holds = (
            returncode == 0
            and last.startswith("PASS:")
            and pattern.search(last) is not None
        )
        if not holds:
            failures.append(
                f'{check.target}: exit={returncode} last="{last[:200]}" '
                f"expected=/{check.expect}/"
            )
    g2_failures = rule_g2(context, resolved_tip, "")
    if g2_failures:
        try:
            status = context.git("status", "--porcelain", "--untracked-files=all")
            entries = "; ".join(line for line in status.splitlines() if line.strip())
        except Exception as exc:
            entries = f"git status failed: {exc}"
        failures.append(f"a check left the tree dirty: {entries}")
    return failures, records


def run_gate(
    repo, base_arg, tip_arg, manifest_path, manifest_sha256=None, bootstrap=False
):
    repo = os.path.abspath(repo)
    result = GateResult()
    result.gate_sha256 = gate_sha256()
    parsed = parse_manifest(manifest_path)
    resolved_base, base_error = resolve_commit(repo, base_arg)
    resolved_tip, tip_error = resolve_commit(repo, tip_arg)
    context_base = resolved_base if resolved_base is not None else base_arg
    context_tip = resolved_tip if resolved_tip is not None else tip_arg
    context = Context(repo, context_base, context_tip, parsed.manifest)

    failures = []
    if resolved_base is not None:
        if bootstrap:
            refusal = bootstrap_refusal_failure(repo, resolved_base)
            if refusal is not None:
                failures.append(("G0", refusal))
            elif resolved_tip is not None:
                for detail in bootstrap_tip_failures(repo, resolved_tip):
                    failures.append(("G0", detail))
                for detail in bootstrap_changed_failures(
                    repo, resolved_base, resolved_tip
                ):
                    failures.append(("G0", detail))
        else:
            for detail in gate_code_failures(repo, resolved_base):
                failures.append(("G0", detail))
    for detail in rule_g0(
        parsed, base_arg, resolved_base, base_error, manifest_sha256
    ):
        failures.append(("G0", detail))
    for detail in rule_g1(
        context, resolved_base, resolved_tip, base_arg, tip_arg, base_error, tip_error
    ):
        failures.append(("G1", detail))
    for detail in rule_g2(context, resolved_tip, tip_error):
        failures.append(("G2", detail))
    g3_failures, changed_files = rule_g3(context)
    for detail in g3_failures:
        failures.append(("G3", detail))
    for detail in rule_g4(context):
        failures.append(("G4", detail))
    g8_failures, stale_harness = rule_g8(context)
    for detail in stale_harness:
        failures.append(("G0", detail))
    for detail in g8_failures:
        failures.append(("G8", detail))
    g7_failures, commit_count = rule_g7(context)
    for detail in g7_failures:
        failures.append(("G7", detail))

    module_failures, module_ids = run_rule_modules(context)
    failures.extend(module_failures)
    rule_ids = unique_ids(
        ["G0", "G1", "G2", "G3", "G4", "G6", "G7", "G8", *module_ids]
    )
    for required in REQUIRED_RULES:
        if required not in rule_ids:
            failures.append(("G0", f"required rule missing: {required}"))
    pass_name = parsed.manifest.pass_name or "unknown"
    result.pass_name = pass_name
    result.resolved_base = resolved_base
    result.resolved_tip = resolved_tip
    result.manifest_sha256 = parsed.sha256
    result.commit_count = commit_count
    result.check_count = len(parsed.manifest.checks)
    result.bootstrap = bool(bootstrap)

    check_records = []
    if failures:
        failures.append(("G6", "not run: earlier failures"))
    else:
        g6_failures, check_records = run_g6(context, resolved_tip)
        for detail in g6_failures:
            failures.append(("G6", detail))
    result.check_records = check_records

    if failures:
        for rule_id, detail in failures:
            print(f"landing-gate: {rule_id} {clean_detail(detail)}")
        first_rule = failures[0][0]
        print(
            f"FAIL: landing-gate pass={pass_name} failures={len(failures)} first={first_rule}"
        )
        result.returncode = 1
        return result

    if parsed.sha256 is None:
        print("landing-gate: G0 manifest hash unavailable")
        print(f"FAIL: landing-gate pass={pass_name} failures=1 first=G0")
        result.returncode = 1
        return result
    pass_line = (
        f"PASS: landing-gate pass={pass_name} base={resolved_base[:12]} "
        f"tip={resolved_tip[:12]} commits={commit_count} files={len(changed_files)} "
        f"rules={','.join(rule_ids)} checks={result.check_count} "
        f"bootstrap={'yes' if bootstrap else 'no'} "
        f"gate_sha256={result.gate_sha256}"
    )
    ok_path = Path(repo) / "build" / "landing" / f"{resolved_tip}.ok"
    ok_lines = [pass_line, parsed.sha256]
    for target, last in check_records:
        ok_lines.append(f"check {target} {last}")
    try:
        ok_path.parent.mkdir(parents=True, exist_ok=True)
        ok_path.write_text("\n".join(ok_lines) + "\n", encoding="utf-8")
    except OSError as exc:
        print(f"landing-gate: output cannot write {ok_path}: {exc}")
        print(f"FAIL: landing-gate pass={pass_name} failures=1 first=output")
        result.returncode = 1
        return result
    print(pass_line)
    result.returncode = 0
    return result


def fail_land(step, detail, main_moved=False, tip=None):
    if main_moved:
        prefix = f"main_moved=yes main={tip}"
    else:
        prefix = "main_moved=no"
    print(f"FAIL: land {step} {prefix} {clean_detail(detail)}")
    return 1


def git_common_dir(repo):
    proc = run_git(repo, ["rev-parse", "--git-common-dir"], check=False)
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip() or f"exit status {proc.returncode}"
        raise GitError(f"git rev-parse --git-common-dir in {repo}: {detail}")
    out = proc.stdout.strip()
    if not out:
        raise GitError(f"empty git-common-dir in {repo}")
    if not os.path.isabs(out):
        out = os.path.join(repo, out)
    return os.path.realpath(out)


def main_state_problem(main, base):
    proc = run_git(main, ["symbolic-ref", "--short", "HEAD"], check=False)
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip() or f"exit status {proc.returncode}"
        return f"main is not on branch main: {detail}"
    branch = proc.stdout.strip()
    if branch != "main":
        return f"main is on branch {branch!r}, not main"
    proc = run_git(main, ["rev-parse", "HEAD"], check=False)
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip() or f"exit status {proc.returncode}"
        return f"cannot read main HEAD: {detail}"
    head = proc.stdout.strip()
    if head != base:
        return f"main HEAD {head[:12]} is not base {base[:12]}"
    proc = run_git(
        main, ["status", "--porcelain", "--untracked-files=all"], check=False
    )
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip() or f"exit status {proc.returncode}"
        return f"git status failed: {detail}"
    changed = [
        line
        for line in proc.stdout.splitlines()
        if line.strip() and not line.startswith("?? ")
    ]
    if changed:
        entries = "; ".join(changed)
        return f"main has tracked changes: {entries}"
    return None


def land_l4b_problem(main, base, tip):
    proc = run_git(
        main,
        ["diff", "--name-only", "-z", "--no-renames", base, tip],
    )
    paths = [path for path in proc.stdout.split("\0") if path]
    for path in paths:
        parts = path.split("/")
        for depth in range(1, len(parts) + 1):
            prefix = "/".join(parts[:depth])
            target = Path(main) / prefix
            if not os.path.lexists(target):
                continue
            is_full_path = depth == len(parts)
            if target.is_dir() and not target.is_symlink():
                if is_full_path:
                    return prefix
                tracked = run_git(
                    main,
                    ["ls-files", "--", f"{prefix}/"],
                    check=False,
                )
                if tracked.returncode == 0 and tracked.stdout.strip():
                    continue
                return prefix
            tracked = run_git(
                main,
                ["ls-files", "--error-unmatch", "--", prefix],
                check=False,
            )
            if tracked.returncode != 0:
                return prefix
    return None


def land(args):
    main = os.path.abspath(args.main)
    repo = os.path.abspath(args.repo)
    toplevel = run_git(main, ["rev-parse", "--show-toplevel"], check=False)
    if (
        toplevel.returncode != 0
        or os.path.realpath(toplevel.stdout.strip()) != os.path.realpath(main)
    ):
        return fail_land("L1", "--main is not the top level of a repository")
    if os.path.realpath(main) == os.path.realpath(repo):
        return fail_land("L1", "main and repo are the same directory")
    try:
        main_common = git_common_dir(main)
        repo_common = git_common_dir(repo)
    except Exception as exc:
        return fail_land("L1", str(exc))
    if main_common != repo_common:
        return fail_land("L1", f"different repositories: {main_common} != {repo_common}")

    resolved_base, base_error = resolve_commit(main, args.base)
    if resolved_base is None:
        return fail_land("L2", f"cannot resolve base {args.base}: {base_error}")
    problem = main_state_problem(main, resolved_base)
    if problem is not None:
        return fail_land("L2", problem)

    gate = run_gate(
        repo,
        args.base,
        args.tip,
        args.manifest,
        args.manifest_sha256,
        args.bootstrap,
    )
    if gate.returncode != 0:
        return fail_land("L3", "gate failed")

    base_hash = gate.resolved_base
    tip_hash = gate.resolved_tip
    problem = main_state_problem(main, base_hash)
    if problem is not None:
        return fail_land("L4", problem)

    try:
        prefix = land_l4b_problem(main, base_hash, tip_hash)
    except GitError as exc:
        return fail_land("L4b", str(exc))
    if prefix is not None:
        return fail_land("L4b", f"{prefix} exists in main and is not tracked")

    proc = run_git(
        main,
        ["-c", "core.hooksPath=/dev/null", "merge", "--ff-only", tip_hash],
        check=False,
    )
    if proc.returncode != 0:
        detail = "\n".join(
            part
            for part in ((proc.stdout or "").strip(), (proc.stderr or "").strip())
            if part
        )
        if not detail:
            detail = f"exit status {proc.returncode}"
        return fail_land("L5", detail)

    proc = run_git(main, ["rev-parse", "HEAD"], check=False)
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip() or f"exit status {proc.returncode}"
        return fail_land("L6", detail, main_moved=True, tip=tip_hash)
    head = proc.stdout.strip()
    if head != tip_hash:
        return fail_land(
            "L6",
            f"HEAD {head[:12]} is not tip {tip_hash[:12]}",
            main_moved=True,
            tip=tip_hash,
        )

    log_path = Path(main) / "local" / "landing-log.txt"
    timestamp = datetime.now(timezone.utc).isoformat(timespec="seconds")
    log_lines = [
        f"{timestamp} pass={gate.pass_name} base={base_hash} tip={tip_hash} "
        f"manifest_sha256={gate.manifest_sha256} checks={gate.check_count} "
        f"bootstrap={'yes' if gate.bootstrap else 'no'} "
        f"gate_sha256={gate.gate_sha256}"
    ]
    for target, last in gate.check_records:
        log_lines.append(f"  check {target} {last}")
    try:
        log_path.parent.mkdir(parents=True, exist_ok=True)
        with log_path.open("a", encoding="utf-8") as handle:
            handle.write("\n".join(log_lines) + "\n")
    except OSError as exc:
        return fail_land(
            "L7",
            f"cannot append {log_path}: {exc}",
            main_moved=True,
            tip=tip_hash,
        )

    print(
        f"PASS: land pass={gate.pass_name} main={base_hash[:12]}->{tip_hash[:12]} "
        f"commits={gate.commit_count} checks={gate.check_count} "
        f"manifest_sha256={gate.manifest_sha256} "
        f"bootstrap={'yes' if gate.bootstrap else 'no'} "
        f"gate_sha256={gate.gate_sha256}"
    )
    return 0


class GateArgumentParser(argparse.ArgumentParser):
    def error(self, message):
        print(f"FAIL: {self.prog}: {message}")
        raise SystemExit(2)


def land_main(argv):
    parser = GateArgumentParser(
        prog="landing_gate.py land", description="Land a passing branch by fast-forward"
    )
    parser.add_argument("--repo", required=True)
    parser.add_argument("--main", required=True)
    parser.add_argument("--base", required=True)
    parser.add_argument("--tip", required=True)
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--manifest-sha256", default=None)
    parser.add_argument("--bootstrap", action="store_true")
    args = parser.parse_args(argv)
    if (
        not args.repo
        or not args.main
        or not args.base
        or not args.tip
        or not args.manifest
    ):
        parser.error("--repo, --main, --base, --tip and --manifest must not be empty")
    if not args.manifest_sha256:
        print("FAIL: land missing required --manifest-sha256")
        return 2
    return land(args)


def main(argv=None):
    if argv is None:
        argv = sys.argv[1:]
    else:
        argv = list(argv)
    if argv and argv[0] == "land":
        return land_main(argv[1:])
    parser = GateArgumentParser(description="Strict landing gate")
    parser.add_argument("--repo", required=True)
    parser.add_argument("--base", required=True)
    parser.add_argument("--tip", required=True)
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--manifest-sha256", default=None)
    parser.add_argument("--bootstrap", action="store_true")
    args = parser.parse_args(argv)
    if not args.repo or not args.base or not args.tip or not args.manifest:
        parser.error("--repo, --base, --tip and --manifest must not be empty")
    if not args.manifest_sha256:
        print("FAIL: landing-gate missing required --manifest-sha256")
        return 2
    result = run_gate(
        args.repo,
        args.base,
        args.tip,
        args.manifest,
        args.manifest_sha256,
        args.bootstrap,
    )
    return result.returncode


if __name__ == "__main__":
    sys.exit(main())
