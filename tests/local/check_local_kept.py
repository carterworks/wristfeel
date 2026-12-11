#!/usr/bin/env python3
"""check-local-kept: no make target or ./dev command removes or writes local/.

usage: check_local_kept.py <repository root> <work dir>

Everything runs in a scratch copy of the tree under <work dir>; the real
local/ of no checkout is ever read or written."""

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

SCANNED_SUFFIXES = (".mk", ".sh", ".bash", ".py", ".c", ".h", ".nix")
SCANNED_NAMES = {"Makefile", "dev", "play"}

LOCAL_MENTION = re.compile(r"(?<!usr/)(?<![\w.~-])local/|[\"']local[\"']")
WRITE_OR_REMOVE = re.compile(
    r"\b(rm|rmdir|mv|cp|rsync|mkdir|touch|tee|install|ln|unlink|truncate|dd)\b"
    r"|>|-delete\b|rmtree|shutil\.|os\.(remove|rename|replace|makedirs|mkdir|unlink)"
    r"|\.(write_text|write_bytes|touch|mkdir|unlink|rmdir|rename|replace)\("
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


def writers_of_local(tree):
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
                if LOCAL_MENTION.search(line) and WRITE_OR_REMOVE.search(line):
                    offenders.append(f"{relative}:{number}: {line.strip()}")
    return offenders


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

    offenders = writers_of_local(tree)
    if offenders:
        fail("a command outside the allow-list removes or writes under local/:\n" + "\n".join(offenders))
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
    if not any("zz_negative_control.mk" in o for o in writers_of_local(tree)):
        fail("negative control: the scan did not flag 'rm -rf local/sessions' in mk/zz_negative_control.mk")
    print(f"negative control: a planted target {NEGATIVE_TARGET} (rm -rf local/sessions) is enumerated, its removal is detected, and the scan flags it")
    cases += 1

    shutil.rmtree(tree)
    seconds = time.monotonic() - started
    print(f"PASS: check-local-kept cases={cases} targets={','.join(targets)} planted={len(PLANTED)} "
          f"build_work={build_work_summary} files_copied={copied} seconds={seconds:.1f}")


main()
