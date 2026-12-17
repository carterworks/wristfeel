#!/usr/bin/env python3
import hashlib
import os
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reproducible_scan

ROOT = Path(__file__).resolve().parents[2]
WORK = ROOT / "build" / "work" / "reproducible-two-commits"
BINARIES = [
    "build/ristar",
    "build/ristar-headless",
    "build/ristar-trace",
    "build/oracle/refemu",
]
TWO_COMMIT_BINARIES = [
    "build/ristar",
    "build/ristar-headless",
    "build/ristar-trace",
    "build/ristar-trace-defer",
    "build/ristar-decomp",
    "build/ristar-decomp-headless",
    "build/ristar-decomp-trace",
    "build/ristar-decomp-trace-defer",
]
OBJECT_DIRS = ["build/game-obj", "build/game-obj-trace"]


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run_logged(command, tree, log):
    with open(log, "ab") as handle:
        handle.write(("\n$ " + " ".join(command) + "\n").encode())
        handle.flush()
        result = subprocess.run(command, cwd=tree, stdout=handle,
                                stderr=subprocess.STDOUT)
    return result.returncode


def resolve_commit(tree, message):
    subprocess.run(["git", "-C", str(tree), "add", "-A"], check=True)
    subprocess.run(["git", "-C", str(tree), "commit", "-q", "-m", message],
                   check=True)


def git_config(tree):
    for key, value in (("user.name", "check-reproducible-build"),
                       ("user.email", "check-reproducible-build@example.invalid"),
                       ("commit.gpgsign", "false"),
                       ("core.autocrlf", "false")):
        subprocess.run(["git", "-C", str(tree), "config", key, value], check=True)


def listed_files():
    raw = subprocess.check_output(
        ["git", "ls-files", "-z", "-co", "--exclude-standard"], cwd=ROOT)
    return sorted(name.decode() for name in raw.split(b"\0") if name)


def copy_sources(tree):
    if tree.parent.exists():
        shutil.rmtree(tree.parent)
    tree.mkdir(parents=True)
    for relative in listed_files():
        source = ROOT / relative
        if not os.path.lexists(source) or source.is_dir():
            continue
        destination = tree / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        if source.is_symlink():
            os.symlink(os.readlink(source), destination)
        else:
            shutil.copy2(source, destination)
    rom = tree / "rom" / "ristar.md"
    if not os.path.lexists(rom):
        rom.parent.mkdir(parents=True, exist_ok=True)
        os.symlink(str(ROOT / "rom" / "ristar.md"), rom)
    subprocess.run(["git", "-C", str(tree), "init", "-q"], check=True)
    git_config(tree)
    resolve_commit(tree, "commit A")


def build_set(tree, log, label):
    for command in (["./dev", "build"], ["./dev", "decomp"]):
        rc = run_logged(command, tree, log)
        if rc != 0:
            tail = log.read_text(errors="replace").splitlines()[-15:]
            print(f"FAIL: check-reproducible-build {label} {command} rc={rc}")
            for line in tail:
                print(line)
            return False
    return True


def digests(tree):
    values = {}
    for relative in TWO_COMMIT_BINARIES:
        path = tree / relative
        values[relative] = sha(path) if path.is_file() else "missing"
    return values


def differences(left, right):
    equal = 0
    different = []
    for relative in TWO_COMMIT_BINARIES:
        if left[relative] != "missing" and left[relative] == right[relative]:
            equal += 1
        else:
            different.append(relative)
    return equal, different


def main():
    result = reproducible_scan.scan(ROOT, BINARIES, OBJECT_DIRS)
    if result["missing"]:
        print("FAIL: check-reproducible-build missing=" + ",".join(result["missing"]))
        return 1
    if result["readelf_errors"]:
        print("FAIL: check-reproducible-build readelf=" + ",".join(result["readelf_errors"]))
        return 1
    if result["path_occurrences"]:
        details = ",".join(f"{name}:{count}" for name, count in result["per_binary"].items() if count)
        print(f"FAIL: check-reproducible-build path_in_binary={details}")
        return 1
    if result["runpath_outside_store"]:
        print("FAIL: check-reproducible-build runpath_outside_store=" + ",".join(result["runpath_details"]))
        return 1
    if result["missing_object_dirs"]:
        print("FAIL: check-reproducible-build missing_objects_dir=" + ",".join(result["missing_object_dirs"]))
        return 1
    if result["objects_with_path"]:
        print("FAIL: check-reproducible-build path_in_objects=" + ",".join(result["objects_with_path"]))
        return 1

    tree = WORK / "tree"
    log = WORK / "build.log"
    WORK.mkdir(parents=True, exist_ok=True)
    log.write_text("", encoding="utf-8")
    copy_sources(tree)
    if not build_set(tree, log, "commit A build"):
        return 1
    commit_a = subprocess.check_output(["git", "-C", str(tree), "rev-parse", "--short", "HEAD"],
                                       text=True).strip()
    side_a = (tree / "build" / "build-id.txt").read_text(encoding="utf-8").strip()
    if side_a != f"commit {commit_a} at build time":
        print(f"FAIL: check-reproducible-build commit A side file={side_a!r}")
        return 1
    digests_a = digests(tree)
    (WORK / "digests-A.txt").write_text(
        "".join(f"{value}  {name}\n" for name, value in digests_a.items()), encoding="utf-8")
    (WORK / "side-A.txt").write_text(side_a + "\n", encoding="utf-8")
    if "missing" in digests_a.values():
        missing = ",".join(name for name, value in digests_a.items() if value == "missing")
        print(f"FAIL: check-reproducible-build commit A missing={missing}")
        return 1
    run_logged(["git", "commit", "--allow-empty", "-q", "-m", "empty commit B"], tree, log)
    commit_b = subprocess.check_output(["git", "-C", str(tree), "rev-parse", "--short", "HEAD"],
                                       text=True).strip()
    if commit_b == commit_a:
        print("FAIL: check-reproducible-build empty commit did not change HEAD")
        return 1
    if not build_set(tree, log, "commit B build"):
        return 1
    side_b = (tree / "build" / "build-id.txt").read_text(encoding="utf-8").strip()
    if side_b != f"commit {commit_b} at build time":
        print(f"FAIL: check-reproducible-build commit B side file={side_b!r}")
        return 1
    digests_b = digests(tree)
    (WORK / "digests-B.txt").write_text(
        "".join(f"{value}  {name}\n" for name, value in digests_b.items()), encoding="utf-8")
    (WORK / "side-B.txt").write_text(side_b + "\n", encoding="utf-8")
    equal, different = differences(digests_a, digests_b)
    if equal != len(TWO_COMMIT_BINARIES):
        print(f"FAIL: check-reproducible-build two_commits_equal={equal}/{len(TWO_COMMIT_BINARIES)} differs={','.join(different)}")
        return 1
    print(f"ok two-commits: commit A {commit_a} and empty commit B {commit_b} give {equal}/{len(TWO_COMMIT_BINARIES)} identical binaries")

    with open(tree / "Makefile", "a", encoding="utf-8") as handle:
        handle.write(
            "\nTRAP_PLANT_ID := $(shell git rev-parse --short HEAD)\n"
            "$(GAME_OBJDIR)/src/platform/trap_report.o $(GAME_TRACE_OBJDIR)/src/platform/trap_report.o: "
            "GAME_CFLAGS += -DTRAP_REPORT_BUILD='\"commit $(TRAP_PLANT_ID) at build time\"'\n"
            "$(DECOMP_OBJDIR)/src/platform/trap_report.o $(DECOMP_TRACE_OBJDIR)/src/platform/trap_report.o: "
            "DECOMP_CFLAGS += -DTRAP_REPORT_BUILD='\"commit $(TRAP_PLANT_ID) at build time\"'\n")
    removed = 0
    for path in sorted((tree / "build").rglob("trap_report.o")):
        path.unlink()
        removed += 1
    if removed == 0:
        print("FAIL: check-reproducible-build planted control removed no trap_report.o")
        return 1
    if not build_set(tree, log, "planted flag rebuild"):
        return 1
    digests_planted = digests(tree)
    planted_equal, planted_diff = differences(digests_a, digests_planted)
    if not planted_diff:
        print("FAIL: check-reproducible-build planted commit-id flag not caught")
        return 1
    print(f"ok planted commit-id flag caught: differs={','.join(planted_diff)}")
    print(
        f"PASS: check-reproducible-build binaries={len(BINARIES)} path_occurrences={result['path_occurrences']} "
        f"objects_scanned={result['objects_scanned']} runpath_outside_store={result['runpath_outside_store']} "
        f"two_commits_equal={equal}/{len(TWO_COMMIT_BINARIES)} planted_id=caught"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
