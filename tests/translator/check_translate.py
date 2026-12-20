#!/usr/bin/env python3
"""Byte-for-byte parity of translator/m68k-translate (ristar-translate) with tools/translate.py.

Usage: ./dev -- python3 tests/translator/check_translate.py [--no-rom]

Both translators run on the same command lines, each in a fresh directory
under build/work/translator-parity/translate/{python,rust}/<case>, and every
file of both trees, the file names, stdout (but the generation-time line),
stderr and the exit code are compared.  The ROM part runs the exact and the
decompiled configurations of mk/translate.mk and mk/decomp.mk, and a third
with a few hundred synthetic hand-written functions so that the sync lists,
the deferred set and the replaced-function wrappers carry real weight.  The
ROM-free part (--no-rom, what CI runs) translates a crafted image and runs
every error case: malformed replacements, bad sync lists, bad --segment specs,
missing or unreadable inputs, argparse errors, plus the unchanged-file and
stale-file behaviour of a second run.  Only counts, file names and line
numbers are printed, never generated content or ROM bytes.
"""

import argparse
import json
import os
import resource
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
NAME = "check-translate"
TRANSLATOR = ROOT / "translator"
BINARY = ROOT / "build" / "cargo" / "release" / "ristar-translate"
PYTHON_TOOL = ROOT / "tools" / "translate.py"
WORK = ROOT / "build" / "work" / "translator-parity" / "translate"
SIDES = ("python", "rust")
ROM = ROOT / "rom" / "ristar.md"
DB = ROOT / "db"
RAM_CODE = ROOT / "build" / "gen" / "ramcode_ff9000.bin"
REPLACEMENTS = ROOT / "src" / "game" / "replacements.txt"
SYNTHETIC_FUNCTIONS = 400
MAX_REPORTED = 10
REFUSED_EXITS = {"rte", "rtr", "trap", "stop"}
GENERATION_TIME = "generation time: "


class Results:
    def __init__(self):
        self.cases = 0
        self.errors = 0
        self.files = 0
        self.mismatches = []
        self.timings = []

    def mismatch(self, text):
        self.mismatches.append(text)
        if len(self.mismatches) <= MAX_REPORTED:
            print(f"mismatch {text}")


def build_binary():
    result = subprocess.run(
        ["cargo", "build", "--release", "--quiet", "-j4", "-p", "m68k-translate",
         "--bin", "ristar-translate"],
        cwd=TRANSLATOR, check=False,
    )
    return result.returncode == 0 and BINARY.exists()


def command(side, args):
    if side == "python":
        return [sys.executable, str(PYTHON_TOOL), *args]
    return [str(BINARY), *args]


def run(side, args, cwd, env=None):
    started = time.monotonic()
    result = subprocess.run(command(side, args), cwd=cwd, capture_output=True, check=False,
                            env=env)
    return result.returncode, result.stdout, result.stderr, time.monotonic() - started


def without_generation_time(stdout):
    return b"".join(
        line for line in stdout.splitlines(keepends=True)
        if not line.startswith(GENERATION_TIME.encode())
    )


def first_difference(left, right):
    left_lines = left.split(b"\n")
    right_lines = right.split(b"\n")
    for number, (a, b) in enumerate(zip(left_lines, right_lines), 1):
        if a != b:
            return number
    return min(len(left_lines), len(right_lines)) + 1


def tree(directory):
    files = {}
    for path in sorted(directory.rglob("*")):
        if path.is_file():
            files[path.relative_to(directory).as_posix()] = path.read_bytes()
    return files


def compare_trees(results, label, left_dir, right_dir):
    left = tree(left_dir)
    right = tree(right_dir)
    for name in sorted(set(left) ^ set(right)):
        side = "python" if name in left else "rust"
        results.mismatch(f"case={label} file={name} only_in={side}")
    same = 0
    for name in sorted(set(left) & set(right)):
        if left[name] != right[name]:
            line = first_difference(left[name], right[name])
            results.mismatch(f"case={label} file={name} line={line}")
        else:
            same += 1
    results.files += same
    return len(left)


def compare_outcomes(results, label, outcomes):
    (py_code, py_out, py_err, _), (rs_code, rs_out, rs_err, _) = outcomes
    if py_code != rs_code:
        results.mismatch(f"case={label} exit python={py_code} rust={rs_code}")
    if without_generation_time(py_out) != without_generation_time(rs_out):
        line = first_difference(without_generation_time(py_out), without_generation_time(rs_out))
        results.mismatch(f"case={label} stdout line={line}")
    if py_err != rs_err:
        results.mismatch(f"case={label} stderr line={first_difference(py_err, rs_err)}")


def case_dirs(label):
    dirs = []
    for side in SIDES:
        directory = WORK / side / label
        shutil.rmtree(directory, ignore_errors=True)
        directory.mkdir(parents=True)
        dirs.append(directory)
    return dirs


def run_case(results, label, args, files=None, expect_error=False, expect_text=None):
    """Runs one command line on both sides; `files` maps a relative path to
    the bytes (or None for a directory) placed in each case directory first,
    and `expect_text` must appear in the Python's stdout or stderr."""
    dirs = case_dirs(label)
    for directory in dirs:
        for relative, data in (files or {}).items():
            path = directory / relative
            if data is None:
                path.mkdir(parents=True, exist_ok=True)
            else:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
    outcomes = [run(side, args, directory) for side, directory in zip(SIDES, dirs)]
    compare_outcomes(results, label, outcomes)
    count = compare_trees(results, label, dirs[0], dirs[1])
    results.cases += 1
    failed = outcomes[0][0] != 0
    results.errors += failed
    if failed != expect_error:
        results.mismatch(f"case={label} python exit={outcomes[0][0]} expected "
                         f"{'an error' if expect_error else 'success'}")
    if expect_text is not None and expect_text.encode() not in outcomes[0][1] + outcomes[0][2]:
        results.mismatch(f"case={label} python did not print the intended message")
    return dirs, outcomes, count


# The crafted image: a reset routine calling one routine per sync-list rule,
# and a RAM segment entered through `jsr $8000.w`, so at $FFFF8000.

def words(*values):
    return b"".join(value.to_bytes(2, "big") for value in values)


ROUTINES = {
    0x300: words(0x4E71, 0x4E71, 0x7001, 0x4E75),
    0x320: words(0x4E71, 0x4A39, 0x00A1, 0x0001, 0x4E71, 0x4E75),
    0x340: words(0x4E71, 0x46FC, 0x2700, 0x4E71, 0x4E75),
    0x360: words(0x7003, 0x4E71, 0x51C8, 0xFFFC, 0x4E75),
    0x380: words(0x80FC, 0x0003, 0x80FC, 0x0005, 0x4E75),
    0x3A0: words(0x4E71, 0x4E40, 0x4E75),
    0x3C0: words(0x4E71, 0x600C),
    0x3C4: words(0x7002, 0x6008),
    0x3D0: words(0x4E71, 0x4E75),
    0x400: words(0x4EB8, 0x0300, 0x4E71, 0x4E75),
    0x420: words(0x48E7, 0xFFFE, 0x4CDF, 0x7FFF, 0x4E75),
    0x440: words(0xE3A8, 0xC0C1, 0x5BC0, 0x0BC0, 0x4E75),
    0x500: words(0x4E71, 0x4E75),
}
CALLED = (0x300, 0x320, 0x340, 0x360, 0x380, 0x3A0, 0x3C0, 0x3C4, 0x400, 0x420, 0x440)
RAM_ROUTINE = words(0x41FA, 0x0006, 0x6102, 0x4E75, 0x4E71, 0x4E75)


def crafted_rom():
    rom = bytearray(0x1000)
    rom[0:4] = (0x00FFFE00).to_bytes(4, "big")
    for vector in range(8, 0x100, 4):
        rom[vector:vector + 4] = (0x1F0).to_bytes(4, "big")
    rom[4:8] = (0x200).to_bytes(4, "big")
    rom[0x1F0:0x1F2] = words(0x4E73)
    reset = b"".join(words(0x4EB8, addr) for addr in CALLED)
    reset += words(0x4EB8, 0x8000, 0x60FE)
    rom[0x200:0x200 + len(reset)] = reset
    for addr, code in ROUTINES.items():
        rom[addr:addr + len(code)] = code
    return bytes(rom)


CRAFTED_DB = {
    "db/entries.txt": b"0500 reached_only_from_the_database\r\n",
    "db/names.json": b'{"functions": {"300": "straight", "500": "db_only"}, "ram": {}}\r\n',
}

VALID_HAND = (
    "# hand-written functions\r\n\r\n"
    "0300 hand_0300 sync=\r\n"
    "0320 hand_0320 sync=322\r\n"
    "0360 hand_0360 sync=0x362\r\n"
    "0400 hand_0400 sync=\r\n"
    "0440 hand_0440 sync=442,444,446\r\n"
    "ff8000 hand_ram sync=ff8004,FF8006\r\n"
    "ffea70 ram_shared\r\n"
    "FFEB00 ram_shared\r\n"
    "  \r\n"
)

# Each error case: its input and a piece of the message the Python must
# print, so that a case cannot pass by failing for another reason.
REPLACEMENT_ERRORS = {
    "fields-1": ("0300\n", "ValueError: replacements.txt:1: expected ADDRESS SYMBOL"),
    "fields-4": ("0300 a sync= extra\n", "expected ADDRESS SYMBOL"),
    "address": ("03G0 h sync=\n", "replacements.txt:1: invalid address"),
    "twice": ("0300 h sync=\n300 h2 sync=\n", "replacements.txt:2: 000300 is listed twice"),
    "sync-field": ("0300 h async=\n", "expected sync= as the third field"),
    "sync-empty": ("0300 h sync=302,,304\n", "empty sync address"),
    "sync-invalid": ("0300 h sync=30Z\n", "invalid sync address '30Z'"),
    "sync-duplicate": ("0300 h sync=302,0x302\n", "duplicate sync address"),
    "inside-without-sync": ("0300 h\n", "is inside the image, so it needs an explicit sync="),
    "outside-with-sync": ("FFEA70 r sync=\n", "is outside the image and has no translated body"),
}

SYNC_ERRORS = {
    "lists-entry": ("0300 h sync=300\n", "sync= lists the entry 000300"),
    "not-a-start": ("0300 h sync=301\n", "sync point 000301 is not an instruction start"),
    "hardware": ("0320 h sync=\n", "accesses hardware address A10001 but is not a sync point"),
    "sr-write": ("0340 h sync=\n", "instruction 000342 writes SR but is not a sync point"),
    "cycle": ("0360 h sync=\n", "control-flow cycle through 000362 has no sync point"),
    "lump-divide": ("0380 h sync=\n", "cost from 000380 to the next sync point"),
    "lump-movem": ("0420 h sync=\n", "cost from 000420 to the next sync point"),
    "deferral-after-sr": ("0340 h sync=342\n", "deferral set: 000346 follows the SR write"),
    "deferral-trap": ("03A0 h sync=\n", "deferral set: 0003A2 is TRAP"),
    "deferral-shared": ("03C0 h sync=\n", "deferral set: 0003D0 is shared by functions"),
    "deferral-ram": ("FF8000 h sync=\n", "deferral set: FF8004 is in the RAM-segment function"),
    "second-replacement": ("0300 h sync=\n0360 h2 sync=\n", "function 000360: control-flow"),
}

SEGMENT_ERRORS = {
    "fields-1": (["FF8000"], "--segment needs BASE:FILE[:NAME[:PC_HIGH]], got 'FF8000'"),
    "fields-5": (["FF8000:ram.bin:ram:ff:x"], "--segment needs"),
    "base": (["XYZ:ram.bin"], "invalid literal for int() with base 16: 'XYZ'"),
    "missing-file": (["FF8000:missing.bin"], "FileNotFoundError: [Errno 2]"),
    "overlaps-rom": (["000100:ram.bin"], "overlaps segment 'rom'"),
    "does-not-fit": (["FFFFFF:ram.bin"], "does not fit in the 24-bit address space"),
    "pc-high": (["FF8000:ram.bin:ram:zz"], "invalid literal for int() with base 16: 'zz'"),
    "overlaps-segment": (["FF8000:ram.bin", "FF8004:ram.bin:second"], "overlaps segment 'ram.bin'"),
}

ARGPARSE_CASES = {
    "none": ([], "the following arguments are required: --rom"),
    "rom-without-value": (["--rom"], "argument --rom: expected one argument"),
    "ambiguous": (["--r", "x"], "ambiguous option: --r could match --rom, --replacements"),
    "unrecognized": (["--rom", "x", "y", "--zz"], "unrecognized arguments: y --zz"),
    "explicit-flag": (["--rom", "x", "--no-hand=1"], "ignored explicit argument '1'"),
    "help": (["--help"], "show this help message and exit"),
}


def crafted_inputs():
    return {"rom.bin": crafted_rom(), "ram.bin": RAM_ROUTINE, **CRAFTED_DB}


def base_args(replacements=True, segment="FF8000:ram.bin:ram"):
    args = ["--rom", "rom.bin", "--db", "db", "--out", "gen", "--segment", segment]
    if replacements:
        args += ["--replacements", "replacements.txt"]
    return args


def rerun_case(results):
    """A second run into the same trees leaves unchanged files alone,
    rewrites a changed one and removes stale gen_NNN.c files."""
    label = "crafted/rerun"
    args = base_args() + ["--verify-out", "vgen/gen"]
    inputs = {**crafted_inputs(), "replacements.txt": VALID_HAND.encode()}
    dirs, _, _ = run_case(results, label, args, inputs)
    planted = {
        "gen/gen_999.c": b"stale\n",
        "gen/gen_0000.c": b"not a function file name\n",
        "gen/gen_\u0661\u0662\u0663.c": b"unicode digits match \\d\n",
        "vgen/gen/gen_998.c": b"stale\n",
    }
    changed_sets = []
    for side, directory in zip(SIDES, dirs):
        for relative, data in planted.items():
            (directory / relative).write_bytes(data)
        functab = directory / "gen" / "gen_functab.c"
        functab.write_bytes(functab.read_bytes() + b"/* edited */\n")
        before = {
            path.relative_to(directory).as_posix(): path.stat().st_mtime_ns
            for path in directory.rglob("*") if path.is_file()
        }
        outcome = run(side, args, directory)
        if outcome[0] != 0:
            results.mismatch(f"case={label} second run {side} exit={outcome[0]}")
        after = {
            path.relative_to(directory).as_posix(): path.stat().st_mtime_ns
            for path in directory.rglob("*") if path.is_file()
        }
        changed = sorted(name for name in after if before.get(name) != after[name])
        removed = sorted(set(before) - set(after))
        changed_sets.append((changed, removed))
    if changed_sets[0] != changed_sets[1]:
        results.mismatch(f"case={label} rewritten or removed files differ")
    changed, removed = changed_sets[0]
    if "gen/gen_functab.c" not in changed or not removed:
        results.mismatch(f"case={label} python did not rewrite or remove as expected")
    compare_trees(results, label + "-second", dirs[0], dirs[1])
    results.cases += 1
    print(f"rerun: rewritten={len(changed)} removed={len(removed)}")


def no_rom_cases(results):
    inputs = crafted_inputs()
    run_case(results, "crafted/plain", base_args(False), inputs)
    run_case(results, "crafted/hand",
             base_args(segment="FF8000:ram.bin:ram:7f")
             + ["--verify-out", "vgen/gen", "--segment", "FFC000:ram.bin:copy"],
             {**inputs, "replacements.txt": VALID_HAND.encode()})
    run_case(results, "crafted/no-hand", base_args() + ["--no-hand", "--quiet"],
             {**inputs, "replacements.txt": ("zz h sync=,,\n" + VALID_HAND).encode()})
    run_case(results, "crafted/no-db", ["--rom", "rom.bin", "--out", "o/gen"],
             {"rom.bin": inputs["rom.bin"]})
    rerun_case(results)
    for group, cases in (("replacements", REPLACEMENT_ERRORS), ("sync", SYNC_ERRORS)):
        for label, (text, expected) in cases.items():
            run_case(results, f"{group}/{label}", base_args(),
                     {**inputs, "replacements.txt": text.encode()}, True, expected)
    for label, (specs, expected) in SEGMENT_ERRORS.items():
        args = ["--rom", "rom.bin", "--out", "gen"]
        for spec in specs:
            args += ["--segment", spec]
        run_case(results, f"segment/{label}", args, inputs, True, expected)
    other_errors = {
        "rom-missing": (["--rom", "missing.bin"], {}, "FileNotFoundError: [Errno 2]"),
        "rom-directory": (["--rom", "."], {}, "IsADirectoryError: [Errno 21]"),
        "replacements-directory": (base_args(), {"replacements.txt": None}, "IsADirectoryError"),
        "replacements-not-utf8": (base_args(), {"replacements.txt": b"0300 h sync=\n\xff\xfe\n"},
                                  "UnicodeDecodeError: 'utf-8' codec can't decode byte 0xff"),
        "db-entry-line": (base_args(False), {"db/entries.txt": b"0500 ok\nzz boot\n"},
                          "ValueError: db/entries.txt:2: invalid entry line"),
        "db-names-json": (base_args(False), {"db/names.json": b'{"functions": {\r\n'},
                          "JSONDecodeError"),
        "out-is-a-file": (base_args(False), {"gen": b"a file\n"}, "FileExistsError: [Errno 17]"),
        "out-under-a-file": (["--rom", "rom.bin", "--out", "gen/sub"], {"gen": b"a file\n"},
                             "NotADirectoryError: [Errno 20] Not a directory: 'gen/sub'"),
        "verify-is-a-file": (base_args(False) + ["--verify-out", "v"], {"v": b"a file\n"},
                             "FileExistsError: [Errno 17] File exists: 'v'"),
    }
    for label, (args, extra, expected) in other_errors.items():
        run_case(results, f"inputs/{label}", args, {**inputs, **extra}, True, expected)
    for label, (args, expected) in ARGPARSE_CASES.items():
        run_case(results, f"argparse/{label}", args, None, label != "help", expected)


def synthetic_replacements(functions_json):
    """Hand-written replacements for real functions whose sync lists pass:
    every interior instruction is a sync point except a scattered few that
    the deferral rules allow."""
    functions = json.loads(functions_json.read_text())["functions"]
    owners = {}
    for function in functions:
        for insn in function["instructions"]:
            owners[insn["address"]] = owners.get(insn["address"], 0) + 1
    lines = []
    for function in functions:
        insns = function["instructions"]
        if function["ram"] or function["shared"] or len(insns) < 3:
            continue
        if any(insn["extra"] and insn["max_extra"] is None for insn in insns):
            continue
        if any(insn["cost"] + (insn["max_extra"] or 0) > 450 for insn in insns):
            continue
        writers = {insn["address"] for insn in insns if insn["writes_sr"]}
        after_writer = {edge["to"] for edge in function["edges"]
                        if edge["kind"] == "fall" and edge["from"] in writers}
        refused = {item["site"] for item in function["exits"] if item["kind"] in REFUSED_EXITS}
        calls = {item["site"] for item in function["calls"]}
        successors = {}
        for edge in function["edges"]:
            successors.setdefault(edge["from"], []).append(edge["kind"])
        entry = function["address"]
        deferred = set()
        for previous, insn in zip(insns, insns[1:]):
            addr = insn["address"]
            if (addr == entry or previous["address"] in deferred or insn["hardware"] == "yes"
                    or insn["writes_sr"] or addr in refused or addr in after_writer
                    or addr in calls or owners[addr] != 1
                    or successors.get(addr) != ["fall"]):
                continue
            deferred.add(addr)
        if not deferred:
            continue
        sync = [insn["address"] for insn in insns
                if insn["address"] != entry and insn["address"] not in deferred]
        lines.append((entry, sync))
    step = max(1, len(lines) // SYNTHETIC_FUNCTIONS)
    chosen = lines[::step][:SYNTHETIC_FUNCTIONS]
    text = []
    for index, (entry, sync) in enumerate(chosen):
        points = ",".join(("%x" if index % 2 else "%06X") % point for point in sync)
        text.append("%06X hand_%06X sync=%s" % (entry, entry, points))
    return "\n".join(text) + "\n", len(chosen)


def thread_cases(results, args, python_dir):
    """The Rust output does not depend on the thread count."""
    for threads in (1, 3):
        label = f"rom/exact-threads-{threads}"
        directory = WORK / "rust" / label
        shutil.rmtree(directory, ignore_errors=True)
        directory.mkdir(parents=True)
        env = {**os.environ, "RAYON_NUM_THREADS": str(threads)}
        code, _, _, seconds = run("rust", args, directory, env)
        if code != 0:
            results.mismatch(f"case={label} exit={code}")
        count = compare_trees(results, label, python_dir, directory)
        results.cases += 1
        print(f"{label}: files={count} rust={seconds:.1f}s")


def rom_cases(results):
    common = ["--rom", str(ROM), "--db", str(DB), "--out", "gen",
              "--segment", f"FF9000:{RAM_CODE}:ff9000"]
    configurations = {
        "rom/exact": common + ["--replacements", str(REPLACEMENTS), "--no-hand"],
        "rom/decomp": common + ["--replacements", str(REPLACEMENTS),
                                "--verify-out", "gen-decomp-verify/gen"],
    }
    for label, args in configurations.items():
        _, outcomes, count = run_case(results, label, args)
        results.timings.append((label, outcomes[0][3], outcomes[1][3]))
        print(f"{label}: files={count} python={outcomes[0][3]:.1f}s rust={outcomes[1][3]:.1f}s")
    thread_cases(results, configurations["rom/exact"], WORK / "python" / "rom" / "exact")
    exact_functions = WORK / "python" / "rom" / "exact" / "gen" / "functions.json"
    text, count = synthetic_replacements(exact_functions)
    real = REPLACEMENTS.read_text(encoding="utf-8")
    label = "rom/synthetic-hand"
    synthetic = WORK / "inputs" / "synthetic_replacements.txt"
    synthetic.parent.mkdir(parents=True, exist_ok=True)
    taken = {line.split()[0].upper().zfill(6) for line in real.splitlines() if line.split()}
    kept = [line for line in text.splitlines() if line.split()[0] not in taken]
    synthetic.write_text(real + "\n".join(kept) + "\n", encoding="utf-8")
    _, outcomes, files = run_case(results, label, common + ["--replacements", str(synthetic)])
    deferred = (WORK / "python" / label / "gen" / "deferred.txt").read_bytes().count(b"\n")
    results.timings.append((label, outcomes[0][3], outcomes[1][3]))
    print(f"{label}: functions={len(kept)} deferred={deferred} files={files} "
          f"python={outcomes[0][3]:.1f}s rust={outcomes[1][3]:.1f}s")
    if deferred == 0:
        results.mismatch(f"case={label} no deferred instruction: the synthetic set is vacuous")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--no-rom", action="store_true", help="run only the ROM-free cases")
    arguments = parser.parse_args()
    started = time.monotonic()
    if not build_binary():
        print(f"FAIL: {NAME} cargo build of ristar-translate failed")
        return 1
    if not arguments.no_rom:
        for path in (ROM, RAM_CODE, REPLACEMENTS):
            if not path.exists():
                print(f"FAIL: {NAME} missing {path} (use --no-rom without it)")
                return 1
    for side in SIDES:
        shutil.rmtree(WORK / side, ignore_errors=True)
    results = Results()
    if not arguments.no_rom:
        rom_cases(results)
    no_rom_cases(results)
    elapsed = time.monotonic() - started
    peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss // 1024
    print(f"cases={results.cases} error_cases={results.errors} identical_files={results.files} "
          f"time={elapsed:.1f}s peak_child_rss={peak}MB")
    if results.mismatches:
        print(f"FAIL: {NAME} mismatches={len(results.mismatches)} first: {results.mismatches[0]}")
        return 1
    print(f"PASS: {NAME} files={results.files} cases={results.cases} "
          f"error_cases={results.errors}{' rom=no' if arguments.no_rom else ''}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
