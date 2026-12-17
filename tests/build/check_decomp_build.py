#!/usr/bin/env python3
"""check-decomp-build: the four decompiled binaries come from their own
translation, their own object directories and every accepted hand function.

The real paths are fixed.  --control runs the same scanning functions on
scratch inputs under build/work/side-build/control/ and requires each planted
wrong record to fail.
"""

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REPLACEMENTS = "src/game/replacements.txt"

BINARIES = [
    ("build/ristar-decomp-headless", "build/ristar-decomp-headless.objs"),
    ("build/ristar-decomp", "build/ristar-decomp.objs"),
    ("build/ristar-decomp-trace", "build/ristar-decomp-trace.objs"),
    ("build/ristar-decomp-trace-defer", "build/ristar-decomp-trace-defer.objs"),
]

OBJECT_ROOTS = ("build/decomp-obj/", "build/decomp-obj-trace/")
Z80_DRIVER_OBJECTS = {
    "build/decomp-obj/gen/z80/z80_driver.o": "build/gen/z80/z80_driver.c",
    "build/decomp-obj-trace/gen/z80/z80_driver.o": "build/gen/z80/z80_driver.c",
}
GEN_ROOTS = (
    ("build/decomp-obj/gen/", "build/gen-decomp/"),
    ("build/decomp-obj-trace/gen/", "build/gen-decomp/"),
)
HAND_MARKER = "/src/game/hand/"
HAND_DIR = re.compile(r"/src/game/hand/(fn_[0-9A-Fa-f]{6})/")

CRT_SYMBOLS = (
    "_start", "_init", "_fini", "data_start", "register_tm_clones",
    "deregister_tm_clones", "frame_dummy", "__do_global_dtors_aux",
)
SHARED_SYMBOLS = (
    "main", "m68k_run", "m68k_sync", "io_reset", "vdp_reset", "vdp_dma_update",
    "psg_reset", "psg_write", "sound_init", "sound_reset", "z80_reset", "z80_run",
    "_ZL7fprintfP8_IO_FILEU17pass_object_size1PKcz",
    "_ZL8snprintfPcU17pass_object_size1mPKcz",
)
CONTROL_DIR = "build/work/side-build/control"


def accepted_functions(root):
    path = root / REPLACEMENTS
    if not path.is_file():
        return None, "missing %s" % REPLACEMENTS
    names = []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        text = line.strip()
        if not text or text.startswith("#"):
            continue
        fields = text.split()
        if len(fields) != 3:
            continue
        try:
            address = int(fields[0], 16) & 0xFFFFFF
        except ValueError:
            return None, "%s:%d: invalid address %r" % (REPLACEMENTS, number, fields[0])
        names.append("%06X" % address)
    if not names:
        return None, "%s has no three-field accepted function line" % REPLACEMENTS
    return names, None


def read_record(root, record_rel):
    path = root / record_rel
    if not path.is_file():
        return None, "missing link record %s" % record_rel
    entries = [line.strip() for line in path.read_text(encoding="utf-8").splitlines()
               if line.strip()]
    if not entries:
        return None, "empty link record %s" % record_rel
    return entries, None


def check_dependency(root, object_rel, problems):
    if object_rel in Z80_DRIVER_OBJECTS:
        expected = Z80_DRIVER_OBJECTS[object_rel]
    else:
        expected = None
        for prefix, source_prefix in GEN_ROOTS:
            if object_rel.startswith(prefix):
                rel = object_rel[len(prefix):]
                if rel.endswith(".o"):
                    expected = source_prefix + rel[:-2] + ".c"
                break
        if expected is None:
            return
    dep_rel = object_rel[:-2] + ".d" if object_rel.endswith(".o") else object_rel + ".d"
    dep_path = root / dep_rel
    if not dep_path.is_file():
        problems.append("missing dependency file %s for %s" % (dep_rel, object_rel))
        return
    text = dep_path.read_text(encoding="utf-8", errors="replace")
    tokens = set(re.sub(r"\\\n", " ", text).replace(":", " ").split())
    if expected not in tokens:
        problems.append("dependency file %s does not name %s" % (dep_rel, expected))


def scan_hand_objects(record_rel, entries, accepted, problems):
    counts = {}
    for obj in entries:
        if HAND_MARKER not in obj:
            continue
        match = HAND_DIR.search(obj)
        if not match:
            problems.append("record %s has a hand object outside fn_XXXXXX: %s" % (record_rel, obj))
            continue
        name = match.group(1)[3:].upper()
        counts[name] = counts.get(name, 0) + 1
    for name in accepted:
        count = counts.get(name, 0)
        if count != 1:
            problems.append("record %s has %d hand objects for accepted fn_%s, want 1"
                            % (record_rel, count, name))
    for name in sorted(counts):
        if name not in accepted:
            problems.append("record %s has %d hand object(s) for unaccepted fn_%s"
                            % (record_rel, counts[name], name))


def defined_symbols(root, binary_rel):
    proc = subprocess.run(["nm", "--defined-only", "--format=posix", "--", binary_rel],
                          cwd=root, capture_output=True, text=True)
    if proc.returncode != 0:
        detail = proc.stderr.strip().splitlines()
        return None, "nm failed for %s: %s" % (
            binary_rel, detail[0] if detail else "exit %d" % proc.returncode)
    symbols = set()
    for line in proc.stdout.splitlines():
        fields = line.split()
        if len(fields) >= 2 and re.match(r"^[TtWwi]$", fields[1]):
            symbols.add(fields[0])
    return symbols, None


def scan_binary(root, binary_rel, record_rel, accepted, check_symbols=True):
    problems = []
    stats = {"objects": 0, "hand_objects": 0, "symbols_found": 0, "symbols_required": 0}
    binary_path = root / binary_rel
    entries, error = read_record(root, record_rel)
    if not binary_path.is_file():
        problems.append("missing binary %s" % binary_rel)
    if error:
        problems.append(error)
    if entries is None:
        return problems, stats
    stats["objects"] = len(entries)
    binary_mtime = binary_path.stat().st_mtime_ns if binary_path.is_file() else None
    for obj in entries:
        if not obj.startswith(OBJECT_ROOTS):
            problems.append("object %s in record %s is not under build/decomp-obj/ or "
                            "build/decomp-obj-trace/" % (obj, record_rel))
        if HAND_MARKER in obj:
            stats["hand_objects"] += 1
        path = root / obj
        if not path.is_file():
            problems.append("missing object %s from record %s" % (obj, record_rel))
        elif binary_mtime is not None and path.stat().st_mtime_ns > binary_mtime:
            problems.append("object %s is newer than binary %s" % (obj, binary_rel))
        check_dependency(root, obj, problems)
    scan_hand_objects(record_rel, entries, accepted, problems)
    if check_symbols and binary_path.is_file():
        symbols, error = defined_symbols(root, binary_rel)
        if error:
            problems.append(error)
        else:
            for name in accepted:
                for symbol in ("hand_" + name, "orig_" + name, "fn_" + name):
                    stats["symbols_required"] += 1
                    if symbol in symbols:
                        stats["symbols_found"] += 1
                    else:
                        problems.append("%s does not define %s" % (binary_rel, symbol))
    return problems, stats


def oracle_objects(root):
    found = []
    for directory in ("build/oracle/musashi", "build/oracle/refemu-obj",
                      "build/oracle/difftest/musashi"):
        path = root / directory
        if path.is_dir():
            found.extend(p.relative_to(root).as_posix() for p in path.rglob("*.o"))
    return sorted(set(found))


def run_oracle_check(root, records):
    command = ["tools/check_game_objects.sh"]
    for binary_rel, entries in records:
        command.extend(["--binary", binary_rel])
        command.extend(entries)
    command.extend([
        "--object-root", "build/decomp-obj/gen/z80/=build/gen/z80/",
        "--object-root", "build/decomp-obj/gen/=build/gen-decomp/",
        "--object-root", "build/decomp-obj/",
        "--object-root", "build/decomp-obj-trace/gen/z80/=build/gen/z80/",
        "--object-root", "build/decomp-obj-trace/gen/=build/gen-decomp/",
        "--object-root", "build/decomp-obj-trace/defer/rt/=src/platform/",
        "--object-root", "build/decomp-obj-trace/defer/=build/decomp-obj-trace/defer/",
        "--object-root", "build/decomp-obj-trace/",
        "--source-tree", "src",
        "--source-tree", "build/gen-decomp",
        "--source-tree", "build/gen",
        "--source-tree", "build/decomp-obj-trace/defer",
    ])
    for symbol in CRT_SYMBOLS:
        command.extend(["--allow-symbol", symbol])
    for symbol in SHARED_SYMBOLS:
        command.extend(["--shared-symbol", symbol])
    for obj in oracle_objects(root):
        command.extend(["--oracle-object", obj])
    command.extend(["--lib", "-lSDL2"])
    proc = subprocess.run(command, cwd=root, capture_output=True, text=True)
    if proc.returncode == 0:
        return True, ""
    lines = [line.strip() for line in (proc.stdout + "\n" + proc.stderr).splitlines()
             if line.strip()]
    detail = lines[-1] if lines else "exit %d" % proc.returncode
    return False, "check_game_objects: %s" % detail


def scan_build(root, binaries, accepted):
    problems = []
    totals = {"objects": 0, "hand_objects": 0, "symbols_found": 0, "symbols_required": 0}
    records = []
    for binary_rel, record_rel in binaries:
        entries, _ = read_record(root, record_rel)
        if entries is not None:
            records.append((binary_rel, entries))
        found, stats = scan_binary(root, binary_rel, record_rel, accepted)
        problems.extend(found)
        for key in totals:
            totals[key] += stats[key]
    if not problems and len(records) == len(binaries):
        ok, error = run_oracle_check(root, records)
        if not ok:
            problems.append(error)
    return problems, totals


def exact_counterpart(obj):
    if obj.startswith("build/decomp-obj-trace/"):
        return "build/game-obj-trace/" + obj[len("build/decomp-obj-trace/"):]
    if obj.startswith("build/decomp-obj/"):
        return "build/game-obj/" + obj[len("build/decomp-obj/"):]
    raise ValueError("not a decompiled object: %s" % obj)


def control_main():
    root = ROOT
    accepted, error = accepted_functions(root)
    if error:
        print("FAIL: check-decomp-build-control %s" % error)
        return 1
    exact_binary = "build/ristar"
    exact_record = "build/ristar.objs"
    decomp_binary = "build/ristar-decomp"
    decomp_record = "build/ristar-decomp.objs"
    for needed in (exact_binary, exact_record, decomp_binary, decomp_record):
        if not (root / needed).is_file():
            print("FAIL: check-decomp-build-control missing input %s" % needed)
            return 1
    entries, error = read_record(root, decomp_record)
    if error:
        print("FAIL: check-decomp-build-control %s" % error)
        return 1
    decomp_lines = (root / decomp_record).read_text(encoding="utf-8").splitlines()
    work = root / CONTROL_DIR
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)

    def scratch_binary(case):
        directory = work / case
        directory.mkdir(parents=True)
        destination = directory / "ristar-decomp"
        shutil.copyfile(root / decomp_binary, destination)
        return destination.relative_to(root).as_posix(), directory

    def write_record(directory, lines):
        path = directory / "ristar-decomp.objs"
        path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        return path.relative_to(root).as_posix()

    cases = []

    case = "exact-in-decomp-role"
    directory = work / case
    directory.mkdir(parents=True)
    binary_rel = (directory / "ristar-decomp").relative_to(root).as_posix()
    shutil.copyfile(root / exact_binary, root / binary_rel)
    record_rel = (directory / "ristar-decomp.objs").relative_to(root).as_posix()
    shutil.copyfile(root / exact_record, root / record_rel)
    cases.append((case, binary_rel, record_rel, "is not under build/decomp-obj/"))

    case = "record-object-exact-counterpart"
    binary_rel, directory = scratch_binary(case)
    lines = list(decomp_lines)
    replaced = False
    for index, line in enumerate(lines):
        stripped = line.strip()
        if stripped.startswith(("build/decomp-obj/", "build/decomp-obj-trace/")):
            lines[index] = exact_counterpart(stripped)
            replaced = True
            break
    if not replaced:
        print("FAIL: check-decomp-build-control no decompiled object in record")
        return 1
    record_rel = write_record(directory, lines)
    cases.append((case, binary_rel, record_rel, "is not under build/decomp-obj/"))

    case = "missing-record"
    binary_rel, directory = scratch_binary(case)
    record_rel = (directory / "ristar-decomp.objs").relative_to(root).as_posix()
    cases.append((case, binary_rel, record_rel, "missing link record"))

    case = "accepted-hand-object-removed"
    binary_rel, directory = scratch_binary(case)
    target = accepted[0]
    marker = "/src/game/hand/fn_%s/" % target
    lines = []
    removed = False
    for line in decomp_lines:
        if not removed and marker in line:
            removed = True
            continue
        lines.append(line)
    if not removed:
        print("FAIL: check-decomp-build-control no hand object for accepted fn_%s" % target)
        return 1
    record_rel = write_record(directory, lines)
    cases.append((case, binary_rel, record_rel, "for accepted fn_%s" % target))

    case = "unaccepted-hand-object-added"
    binary_rel, directory = scratch_binary(case)
    candidate = next(name for name in ("FFFFFF", "FFFFFE", "000000", "123456")
                     if name not in accepted)
    lines = list(decomp_lines)
    lines.append("build/decomp-obj/src/game/hand/fn_%s/fn_%s.o" % (candidate, candidate))
    record_rel = write_record(directory, lines)
    cases.append((case, binary_rel, record_rel, "for unaccepted fn_%s" % candidate))

    failed_as_expected = 0
    for case, binary_rel, record_rel, expected in cases:
        problems, _ = scan_binary(root, binary_rel, record_rel, accepted)
        if not problems:
            print("FAIL: check-decomp-build-control case %s passed" % case)
            return 1
        matched = [problem for problem in problems if expected in problem]
        if not matched:
            print("FAIL: check-decomp-build-control case %s failed for another reason: %s"
                  % (case, problems[0]))
            return 1
        failed_as_expected += 1
        print("ok %s failed: %s" % (case, matched[0]))
    print("PASS: check-decomp-build-control cases=%d failed_as_expected=%d"
          % (len(cases), failed_as_expected))
    return 0


def check_main():
    root = ROOT
    accepted, error = accepted_functions(root)
    if error:
        print("FAIL: check-decomp-build %s" % error)
        return 1
    problems, totals = scan_build(root, BINARIES, accepted)
    if problems:
        for problem in problems:
            print("error: %s" % problem)
        print("FAIL: check-decomp-build %s" % problems[0])
        return 1
    print("PASS: check-decomp-build accepted=%d binaries=%d records=%d objects=%d "
          "hand_objects=%d symbols=%d/%d oracle_objects=0"
          % (len(accepted), len(BINARIES), len(BINARIES), totals["objects"],
             totals["hand_objects"], totals["symbols_found"], totals["symbols_required"]))
    return 0


def main(argv):
    parser = argparse.ArgumentParser(prog="check_decomp_build.py")
    parser.add_argument("--control", action="store_true")
    args = parser.parse_args(argv)
    if args.control:
        return control_main()
    return check_main()


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
