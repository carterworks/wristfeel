#!/usr/bin/env python3
"""check-local-kept: no make target or ./dev command removes or writes local/.

usage: check_local_kept.py <repository root> <work dir>

Everything runs in a scratch copy of the tree under <work dir>; the real
local/ of no checkout is ever read or written."""

import ast
import hashlib
import os
import re
import shutil
import subprocess
import sys
import time

CLEANING_NAME = re.compile(r"clean|purge|wipe|scrub|regen|reset|nuke|prune|tidy")

# The game's session writer and the evidence tool are the only programs that
# may write there; this check plants files there in its scratch copy.
ALLOWED_WRITERS = {
    "src/platform/session.c",
    "tools/evidence.py",
    "tests/local/check_local_kept.py",
}

PINNED_HELPER = {
    "file": "tests/landing_gate/selftest.py",
    "name": "throwaway_local",
    "sha256": "0aaf5017091fb4f86396491e0d6e61a79f75cc66157be053fe8d85b0e9a20d18",
}

HELPER_NAME = "throwaway_local"

EXACT_LINES = [
    {
        "file": "tests/landing_gate/selftest.py",
        "text": r'(repo / ".gitignore").write_text("/rom/*\n/local/\n", encoding="utf-8")',
        "count": 1,
        "reason": "writes a .gitignore inside a throwaway repository; the word local is file content, not a path",
    },
]

GATE_FILE = "tools/landing_gate.py"
GATE_LOCAL_QUOTE = re.compile(r"""["']/?local(?:/[^"']*)?["']""")
# The line scan cannot see a path built on one line and written on another, so the gate's lines naming local are pinned whole.
GATE_LINES = [
    {
        "text": 'log_path = Path(main) / "local" / "landing-log.txt"',
        "count": 1,
        "kind": "named writer",
        "reason": "the landing gate appends one record per landing to local/landing-log.txt in MAIN; this is the gate's only path under local/",
    },
    {
        "text": 'PRIVATE_PREFIXES = ("rom/", "build/", "local/")',
        "count": 1,
        "kind": "name list",
        "reason": "lists the private top-level path prefixes that rule G4 checks against tracked paths and git check-ignore",
    },
    {
        "text": 'if path in ("rom", "build", "local") or path.startswith(PRIVATE_PREFIXES):',
        "count": 1,
        "kind": "name list",
        "reason": "rule G4 membership test rejecting tracked top-level paths named rom, build or local",
    },
    {
        "text": 'for directory in ("rom", "build", "local"):',
        "count": 1,
        "kind": "name list",
        "reason": "rule G4 loops over private directory names and only runs git check-ignore on {directory}/x, creating or writing nothing",
    },
]

SCANNED_SUFFIXES = (".mk", ".sh", ".bash", ".py", ".c", ".h", ".nix")
SCANNED_NAMES = {"Makefile", "dev", "play"}

LOCAL_MENTION = re.compile(r"(?<!usr/)(?<![\w.~-])local/|[\"']local[\"']")
WRITE_OR_REMOVE = re.compile(
    r"\b(rm|rmdir|mv|cp|rsync|mkdir|touch|tee|install|ln|unlink|truncate|dd)\b"
    r"|>|-delete\b|rmtree|shutil\.|os\.(remove|rename|replace|makedirs|mkdir|unlink)"
    r"|\.(write_text|write_bytes|touch|mkdir|unlink|rmdir|rename|replace)\("
    r"|symlink_to|hardlink_to|os\.symlink|os\.link"
    r"|open\(|fopen|creat\("
)

PLANTED = {
    "local/sessions/20261210-071019-3435017.movie": b"# planted session\n0 .\n120 S\n130 .\n# exit: Ctrl+Q\n# frames: 200\n",
    "local/sessions/20261210-071019-3435017.audio": b"# planted audio log\n# exit: Ctrl+Q\n",
    "local/sessions/20261210-071019-3435017.trap": b"# ristar trap report\ntrap: planted\n",
    "local/evidence/README.txt": b"planted evidence readme\n",
    "local/evidence/level1.mp4": bytes(range(256)) * 64,
    "local/evidence/round1_long.wav": b"RIFF" + bytes(4096),
    "local/deliveries/someone/DELIVERY.md": b"planted delivery\n",
}
PLANTED_BUILD_WORK = {"build/work/someone/PROGRESS.md": b"planted progress\n"}

NEGATIVE_TARGET = "clean-negative-control"
NEGATIVE_MK = f"""
.PHONY: {NEGATIVE_TARGET}
{NEGATIVE_TARGET}:
\trm -rf local/sessions
"""

CONTROL_SELFTEST = PINNED_HELPER["file"]
CONTROL_SELFTEST_LINE = '(repo / "local").write_text("control\\n", encoding="utf-8")\n'
CONTROL_FILES = {
    "tests/local/control_rm.sh": b"#!/bin/sh\nrm -rf local/sessions\n",
    "tests/local/control_path.py": b'from pathlib import Path\n(Path("local") / "x").write_text("control\\n", encoding="utf-8")\n',
    "tests/landing_gate/control_other.py": b'(repo / "local").write_text("control\\n", encoding="utf-8")\n',
}
CONTROL_ALIAS = "tests/landing_gate/control_alias.py"
CONTROL_HELPER_CALL = "tests/landing_gate/control_helper_call.py"


def fail(reason):
    print(f"FAIL: check-local-kept {reason}")
    sys.exit(1)


def digest(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def copy_tree(root, tree):
    listed = subprocess.run(
        ["git", "-C", root, "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        check=True, capture_output=True,
    ).stdout.split(b"\0")
    copied = 0
    for name in listed:
        if not name:
            continue
        relative = name.decode()
        source = os.path.join(root, relative)
        if not os.path.isfile(source) or relative.startswith(("build/", "local/", "rom/")):
            continue
        target = os.path.join(tree, relative)
        os.makedirs(os.path.dirname(target), exist_ok=True)
        shutil.copy2(source, target)
        copied += 1
    return copied


def plant(tree, files):
    for relative, content in files.items():
        path = os.path.join(tree, relative)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(content)


def changed(tree, files):
    problems = []
    for relative, content in files.items():
        path = os.path.join(tree, relative)
        if not os.path.isfile(path):
            problems.append(f"{relative} removed")
        elif digest(path) != hashlib.sha256(content).hexdigest():
            problems.append(f"{relative} changed")
    return problems


def make_targets(tree):
    database = subprocess.run(
        ["make", "--no-print-directory", "-C", tree, "-pRrq", ":"],
        capture_output=True, text=True,
    ).stdout
    targets = set()
    in_files = False
    for line in database.splitlines():
        if line.startswith("# Files"):
            in_files = True
        elif line.startswith("# Finished Make data base"):
            in_files = False
        if not in_files or line.startswith(("#", "\t", " ")) or ":" not in line or "=" in line.split(":", 1)[0]:
            continue
        for name in line.split(":", 1)[0].split():
            if not name.startswith(".") and "/" not in name and "%" not in name and "$" not in name:
                targets.add(name)
    return targets


def dev_words(tree):
    with open(os.path.join(tree, "dev")) as f:
        return set(re.findall(r"[A-Za-z][\w-]*", f.read()))


def cleaning_targets(tree):
    make = make_targets(tree)
    if "clean" not in make:
        fail("the make database lists no 'clean' target, so the enumeration of cleaning targets is broken")
    names = {t for t in make if CLEANING_NAME.search(t)}
    names |= {w for w in dev_words(tree) if CLEANING_NAME.search(w) and w in make}
    names |= {w for w in dev_words(tree) if re.fullmatch(r"(\w+-)*clean(-\w+)*", w)}
    names.discard("check-local-kept")
    names = {n for n in names if not n.startswith("check-")}
    return sorted(names)


def run_targets(tree, targets, log_dir):
    results = []
    for target in targets:
        log = os.path.join(log_dir, f"{target}.log")
        with open(log, "w") as out:
            status = subprocess.run([os.path.join(tree, "dev"), target], cwd=tree, stdout=out, stderr=subprocess.STDOUT).returncode
        results.append((target, status))
    return results


def read_lines(tree, relative):
    try:
        with open(os.path.join(tree, relative), encoding="utf-8", errors="replace") as f:
            return f.readlines()
    except OSError:
        return None


def binding_problems(parsed, relative, name):
    found = set()

    def add(node, kind):
        found.add((getattr(node, "lineno", 1), kind))

    def target_names(node):
        return [
            item
            for item in ast.walk(node)
            if isinstance(item, ast.Name) and item.id == name
        ]

    for node in ast.walk(parsed):
        if isinstance(node, ast.Assign):
            for target in node.targets:
                for item in target_names(target):
                    add(item, "assignment")
        elif isinstance(node, ast.AnnAssign):
            for item in target_names(node.target):
                add(item, "annotated assignment")
        elif isinstance(node, ast.AugAssign):
            for item in target_names(node.target):
                add(item, "augmented assignment")
        elif isinstance(node, ast.NamedExpr):
            for item in target_names(node.target):
                add(item, "walrus")
        elif isinstance(node, (ast.For, ast.AsyncFor)):
            for item in target_names(node.target):
                add(item, "for target")
        elif isinstance(node, (ast.With, ast.AsyncWith)):
            for item in node.items:
                if item.optional_vars is not None:
                    for target in target_names(item.optional_vars):
                        add(target, "with target")
        elif isinstance(node, (ast.Global, ast.Nonlocal)) and name in node.names:
            add(node, "global/nonlocal")
        elif isinstance(node, (ast.Import, ast.ImportFrom)):
            for alias in node.names:
                if alias.asname == name:
                    add(node, "import alias")
        elif isinstance(node, ast.ClassDef) and node.name == name:
            add(node, "class")
        elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.Lambda)):
            args = node.args
            for arg in (
                list(args.posonlyargs)
                + list(args.args)
                + list(args.kwonlyargs)
                + ([args.vararg] if args.vararg else [])
                + ([args.kwarg] if args.kwarg else [])
            ):
                if arg.arg == name:
                    add(arg, "parameter")
    return [
        f"{relative}:{lineno}: binding of {name} ({kind}) other than the pinned def"
        for lineno, kind in sorted(found)
    ]


def pinned_helper(tree, pinned):
    relative = pinned["file"]
    name = pinned["name"]
    lines = read_lines(tree, relative)
    if lines is None:
        return [f"{relative}: pinned helper file is missing"], set()
    try:
        parsed = ast.parse("".join(lines))
    except SyntaxError as exc:
        return [f"{relative}:{exc.lineno}: file does not parse: {exc.msg}"], set()
    definitions = [
        node for node in ast.walk(parsed)
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name == name
    ]
    module_defs = [
        node for node in parsed.body
        if isinstance(node, ast.FunctionDef) and node.name == name
    ]
    problems = binding_problems(parsed, relative, name)
    if len(module_defs) != 1:
        lineno = module_defs[1].lineno if len(module_defs) > 1 else (definitions[0].lineno if definitions else 1)
        problems.append(f"{relative}:{lineno}: expected exactly one module-level def {name}, found {len(module_defs)}")
    for node in definitions:
        if node not in module_defs or (len(module_defs) > 1 and node is not module_defs[0]):
            problems.append(f"{relative}:{node.lineno}: additional definition of {name}")
    for node in module_defs:
        if node.decorator_list:
            problems.append(f"{relative}:{node.lineno}: {name} has a decorator")
    exempt = set()
    if len(module_defs) == 1:
        node = module_defs[0]
        exempt = set(range(node.lineno, node.end_lineno + 1))
        source = "\n".join(line.rstrip("\n") for line in lines[node.lineno - 1:node.end_lineno])
        actual = hashlib.sha256(source.encode("utf-8")).hexdigest()
        if actual != pinned["sha256"]:
            problems.append(f"{relative}:{node.lineno}: helper source sha256 {actual} is not the pinned {pinned['sha256']}")
    return problems, exempt


def gate_lines(tree):
    relative = GATE_FILE
    lines = read_lines(tree, relative)
    if lines is None:
        return [f"{relative}:1: pinned gate file is missing"]
    problems = []
    matching = []
    for number, line in enumerate(lines, 1):
        if GATE_LOCAL_QUOTE.search(line):
            matching.append((number, line.strip()))
    for entry in GATE_LINES:
        text_lines = [number for number, line in enumerate(lines, 1) if line.strip() == entry["text"]]
        if len(text_lines) != entry["count"]:
            lineno = text_lines[0] if text_lines else (matching[0][0] if matching else 1)
            problems.append(
                f"{relative}:{lineno}: stale gate entry {entry['text']!r}: "
                f"expected {entry['count']} line(s), found {len(text_lines)}"
            )
    named = [entry for entry in GATE_LINES if entry["kind"] == "named writer"]
    if len(named) != 1:
        problems.append(f"{relative}:1: expected exactly one named writer entry, found {len(named)}")
    texts = {entry["text"] for entry in GATE_LINES}
    for number, text in matching:
        if text not in texts:
            problems.append(f"{relative}:{number}: line names local but is not a pinned gate entry: {text}")
    return problems


def scan_tree(tree, pinned=PINNED_HELPER, exact=EXACT_LINES):
    problems = []
    helper_lines = set()
    pinned_file = pinned["file"] if pinned else None
    if pinned:
        found, helper_lines = pinned_helper(tree, pinned)
        problems.extend(found)
    exact_ok = {}
    for entry in exact:
        lines = read_lines(tree, entry["file"]) or []
        found = sum(1 for line in lines if line.strip() == entry["text"])
        if found != entry["count"]:
            problems.append(
                f"{entry['file']}: stale exact-line entry {entry['text']!r}: "
                f"expected {entry['count']} line(s), found {found}"
            )
            exact_ok[(entry["file"], entry["text"])] = False
        else:
            exact_ok[(entry["file"], entry["text"])] = True
    problems.extend(gate_lines(tree))
    offenders = []
    for directory, subdirs, files in os.walk(tree):
        relative_dir = os.path.relpath(directory, tree)
        if relative_dir == ".":
            subdirs[:] = [d for d in subdirs if d not in ("build", "local", "rom", ".git")]
        for name in files:
            relative = os.path.normpath(os.path.join(relative_dir, name))
            if relative in ALLOWED_WRITERS or not (name in SCANNED_NAMES or name.endswith(SCANNED_SUFFIXES)):
                continue
            if name.endswith((".c", ".h")) and not relative.startswith(("src/", "tests/")):
                continue
            try:
                with open(os.path.join(directory, name), errors="replace") as f:
                    lines = f.readlines()
            except OSError:
                continue
            for number, line in enumerate(lines, 1):
                stripped = line.strip()
                if relative == pinned_file:
                    if number in helper_lines:
                        continue
                    if HELPER_NAME in line and not LOCAL_MENTION.search(line):
                        continue
                elif HELPER_NAME in line:
                    offenders.append(f"{relative}:{number}: {stripped}")
                    continue
                if (LOCAL_MENTION.search(line) or HELPER_NAME in line) and WRITE_OR_REMOVE.search(line):
                    if exact_ok.get((relative, stripped)):
                        continue
                    offenders.append(f"{relative}:{number}: {stripped}")
    return problems, offenders


def print_allowances():
    for relative in sorted(ALLOWED_WRITERS):
        print(f"allows whole file: {relative}")
    print(
        f"allows pinned helper: {PINNED_HELPER['file']} {PINNED_HELPER['name']} "
        f"sha256={PINNED_HELPER['sha256'][:12]}"
    )
    for entry in EXACT_LINES:
        print(
            f"allows exact line: {entry['file']} count={entry['count']} "
            f"reason={entry['reason']}"
        )
    for entry in GATE_LINES:
        if entry["kind"] == "named writer":
            print(f"allows named writer: {GATE_FILE} {entry['text']}")
        else:
            print(f"allows name list: {GATE_FILE} count={entry['count']} reason={entry['reason']}")


def rewrite_scratch(tree, relative, transform, scan):
    path = os.path.join(tree, relative)
    with open(path, encoding="utf-8") as f:
        original = f.read()
    try:
        with open(path, "w", encoding="utf-8") as f:
            f.write(transform(original))
        return scan()
    finally:
        with open(path, "w", encoding="utf-8") as f:
            f.write(original)


def main():
    root, work = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2])
    enforce_build_work = os.environ.get("LOCAL_KEPT_BUILD_WORK") == "1"
    started = time.monotonic()
    if not work.startswith(os.path.join(root, "build") + os.sep):
        fail(f"the work directory {work} is not under {root}/build")
    tree = os.path.join(work, "tree")
    logs = os.path.join(work, "logs")
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(logs)
    copied = copy_tree(root, tree)
    cases = 0
    print_allowances()

    targets = cleaning_targets(tree)
    plant(tree, PLANTED)
    plant(tree, PLANTED_BUILD_WORK)
    results = run_targets(tree, targets, logs)
    for target, status in results:
        print(f"ran ./dev {target} in the scratch copy: exit {status}")
    problems = changed(tree, PLANTED)
    if problems:
        fail(f"after {' '.join(targets)}: {'; '.join(problems)}")
    print(f"case local_kept: {len(PLANTED)} planted files under local/ byte-identical after {len(targets)} cleaning target(s): {' '.join(targets)}")
    cases += 1

    build_work = changed(tree, PLANTED_BUILD_WORK)
    if enforce_build_work:
        if build_work:
            fail(f"case build_work: {'; '.join(build_work)}")
        print("case build_work: build/work kept")
        cases += 1
        build_work_summary = "kept"
    else:
        build_work_summary = "removed" if build_work else "kept"
        print(f"case build_work (not asserted until LOCAL_KEPT_BUILD_WORK=1): build/work {build_work_summary}")

    problems, offenders = scan_tree(tree)
    if problems or offenders:
        fail("a command outside the allow-list removes or writes under local/:\n" + "\n".join(problems + offenders))
    print(f"case no_writer: no Makefile, script or source outside {', '.join(sorted(ALLOWED_WRITERS))} removes or writes under local/")
    cases += 1

    with open(os.path.join(tree, "mk", "zz_negative_control.mk"), "w") as f:
        f.write(NEGATIVE_MK)
    plant(tree, PLANTED)
    targets_with_bad = cleaning_targets(tree)
    if NEGATIVE_TARGET not in targets_with_bad:
        fail(f"negative control: the enumeration missed {NEGATIVE_TARGET}: {targets_with_bad}")
    run_targets(tree, [NEGATIVE_TARGET], logs)
    if not changed(tree, PLANTED):
        fail(f"negative control: {NEGATIVE_TARGET} ran 'rm -rf local/sessions' and the planted files still compare equal")
    if not any("zz_negative_control.mk" in o for o in scan_tree(tree)[1]):
        fail("negative control: the scan did not flag 'rm -rf local/sessions' in mk/zz_negative_control.mk")
    print(f"negative control: a planted target {NEGATIVE_TARGET} (rm -rf local/sessions) is enumerated, its removal is detected, and the scan flags it")
    cases += 1

    controls = []

    def expect(label, pool, needle, record=True):
        hits = [item for item in pool if needle in item]
        if not hits:
            fail(f"control: {label} was not reported as {needle!r}: {pool}")
        if record:
            controls.append(label)
        print(f"control reported: {hits[0]}")

    plant(tree, CONTROL_FILES)
    with open(os.path.join(tree, CONTROL_SELFTEST), "a", encoding="utf-8") as f:
        f.write(CONTROL_SELFTEST_LINE)
    control_problems, control_offenders = scan_tree(tree)
    expect("tests/local/control_rm.sh", control_offenders, "tests/local/control_rm.sh:")
    expect("tests/local/control_path.py", control_offenders, "tests/local/control_path.py:")
    expect("tests/landing_gate/control_other.py", control_offenders, "tests/landing_gate/control_other.py:")
    selftest_control = [
        offender for offender in control_offenders
        if offender.startswith(CONTROL_SELFTEST + ":")
    ]
    expect("selftest writer outside the helper", selftest_control, '(repo / "local").write_text("control')

    suffix = '\n\ndef throwaway_local(repo):\n    shutil.rmtree(repo / "local")\n'
    problems, offenders = rewrite_scratch(
        tree, PINNED_HELPER["file"], lambda text: text + suffix, lambda: scan_tree(tree)
    )
    expect("second module-level definition", problems, "additional definition of " + HELPER_NAME)

    suffix = '\n\ndef control_nested(repo):\n    def throwaway_local(repo):\n        shutil.rmtree(repo / "local")\n    return throwaway_local\n'
    problems, offenders = rewrite_scratch(
        tree, PINNED_HELPER["file"], lambda text: text + suffix, lambda: scan_tree(tree)
    )
    expect("nested definition", problems, "additional definition of " + HELPER_NAME)

    suffix = '\n\nclass ControlMethod:\n    def throwaway_local(self, repo):\n        shutil.rmtree(repo / "local")\n'
    problems, offenders = rewrite_scratch(
        tree, PINNED_HELPER["file"], lambda text: text + suffix, lambda: scan_tree(tree)
    )
    expect("class method definition", problems, "additional definition of " + HELPER_NAME)

    def add_helper_line(text):
        needle = "def throwaway_local(repo):\n"
        return text.replace(needle, needle + '    control_marker = "changed"\n', 1)

    problems, offenders = rewrite_scratch(tree, PINNED_HELPER["file"], add_helper_line, lambda: scan_tree(tree))
    expect("helper body changed", problems, "helper source sha256")

    helper_call = os.path.join(tree, CONTROL_HELPER_CALL)
    with open(helper_call, "w", encoding="utf-8") as f:
        f.write("throwaway_local(repo).mkdir()\n")
    try:
        problems, offenders = scan_tree(tree)
        expect("helper call in another file", offenders, CONTROL_HELPER_CALL + ":1:")
    finally:
        os.remove(helper_call)

    helper_alias = os.path.join(tree, CONTROL_ALIAS)
    with open(helper_alias, "w", encoding="utf-8") as f:
        f.write("alias = throwaway_local\n")
    try:
        problems, offenders = scan_tree(tree)
        expect("helper alias in another file", offenders, CONTROL_ALIAS + ":1:")
    finally:
        os.remove(helper_alias)

    entry_removed_problems, entry_removed_offenders = scan_tree(tree, pinned=None)
    hit = [
        offender for offender in entry_removed_offenders
        if offender.startswith(PINNED_HELPER["file"] + ":")
        and HELPER_NAME in offender
        and WRITE_OR_REMOVE.search(offender)
    ]
    if not hit:
        fail("control: with the pinned entry removed, no helper call-site write was reported")
    controls.append("pinned entry removed")
    print(f"control reported: pinned entry removed, {len(hit)} helper call-site writes reported")

    def change_gitignore(text):
        return text.replace(r'/rom/*\n/local/', r'/rox/*\n/local/', 1)

    problems, offenders = rewrite_scratch(tree, PINNED_HELPER["file"], change_gitignore, lambda: scan_tree(tree))
    expect("changed exact line reported", offenders, r'"/rox/*\n/local/')
    expect("changed exact line stale", problems, "stale exact-line entry", record=False)

    problems, offenders = rewrite_scratch(
        tree, GATE_FILE, lambda text: text + '\nother = Path(main) / "local" / "x"\n', lambda: scan_tree(tree)
    )
    expect("extra gate path line", problems, r'other = Path(main) / "local" / "x"')

    problems, offenders = rewrite_scratch(
        tree,
        GATE_FILE,
        lambda text: text.replace("landing-log.txt", "landing-log.txtx", 1),
        lambda: scan_tree(tree),
    )
    expect("changed gate named writer line", problems, "landing-log.txtx")
    expect("stale gate entry", problems, "stale gate entry", record=False)

    problems, offenders = rewrite_scratch(
        tree, GATE_FILE, lambda text: text + '\nextra = ("local/",)\n', lambda: scan_tree(tree)
    )
    expect("extra gate name list line", problems, 'extra = ("local/",)')

    suffix = '\n\nshutil.rmtree(ROOT / "local", ignore_errors=True)  # not throwaway_local\n'
    problems, offenders = rewrite_scratch(
        tree, PINNED_HELPER["file"], lambda text: text + suffix, lambda: scan_tree(tree)
    )
    expect("N8 helper-name line with local mention", offenders, 'shutil.rmtree(ROOT / "local"')

    suffix = '\n\nthrowaway_local = lambda repo: Path(repo) / "local"\n'
    problems, offenders = rewrite_scratch(
        tree, PINNED_HELPER["file"], lambda text: text + suffix, lambda: scan_tree(tree)
    )
    expect("N9 assignment binding", problems, "binding of throwaway_local (assignment)")

    suffix = '\n\nimport os as throwaway_local\n'
    problems, offenders = rewrite_scratch(
        tree, PINNED_HELPER["file"], lambda text: text + suffix, lambda: scan_tree(tree)
    )
    expect("N9 import alias binding", problems, "binding of throwaway_local (import alias)")

    symlink_control = os.path.join(tree, "tests", "landing_gate", "control_symlink.py")
    with open(symlink_control, "w", encoding="utf-8") as f:
        f.write('(case_dir / "local").symlink_to(ROOT / "local")\n')
    try:
        problems, offenders = scan_tree(tree)
        expect("N2/N12 symlink_to under local", offenders, "tests/landing_gate/control_symlink.py:1:")
    finally:
        os.remove(symlink_control)

    problems, offenders = rewrite_scratch(
        tree,
        GATE_FILE,
        lambda text: text + '\nside_path = Path(main) / "local/side.txt"\n',
        lambda: scan_tree(tree),
    )
    expect(
        "N7 gate quoted local/ path",
        problems,
        'side_path = Path(main) / "local/side.txt"',
    )

    control_summary = f"{len(controls)}/20"
    print(f"control: {control_summary} planted writers outside the allow-list reported")
    cases += 1

    shutil.rmtree(tree)
    seconds = time.monotonic() - started
    print(f"PASS: check-local-kept cases={cases} targets={','.join(targets)} planted={len(PLANTED)} "
          f"build_work={build_work_summary} files_copied={copied} control_reported={control_summary} seconds={seconds:.1f}")


main()
