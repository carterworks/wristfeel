#!/usr/bin/env python3
"""The WebAssembly side module of translator/wasm-emit against emcc's from the same C.

Usage (in the web shell, which has emcc and node):
    ./dev -- nix develop .#web --command python3 tests/translator/check_wasm_emit.py
        [--no-rom] [--seconds N] [--crafted-seconds N] [--seed N]

ROM-free part (--no-rom runs only this): a crafted image of random 68000 code (illegal
words re-drawn until the translator accepts most of them, plus a RAM segment) is
translated by ristar-translate; ristar-wasm-emit and emcc (objects `-O2 -mtail-call -fPIC
-fvisibility=hidden`, linked `-sSIDE_MODULE=2` with the exported symbols, the way
mk/wasm_side.mk builds the game's side module) each build a side module from that C
without gen_cycles.c, which belongs to the main module; both validate (wasmparser for
ours); the node harness (tests/translator/wasm/harness.mjs) loads both the way the
platform's dynamic linker does and runs every m68k_functab function from seeded random
CPU and RAM states, comparing final state, outcome and the log of runtime calls. Then
refusals: C outside the subset must fail with the file, line and function named; and
the output must not depend on the thread count. Then the same comparison for
tests/translator/wasm/constructs.c, which uses what the emitter accepts beyond the
68000 translator's output (switch, variadic calls, enums, designated initializers,
pointers in data).

ROM part: the same for the game's side module, from a copy of build/gen (the 68000 code
and the Z80 driver, z80/z80_driver.c), for --seconds of runs (default 180); the harness
also compares the z80_driver_image descriptors and runs z80_driver_run from random Z80
states at its dispatch addresses. emcc's module is cached under build/work by the hash of
the C and the flags.

Only counts, sizes, times and function addresses are printed, never generated code or
ROM bytes (AGENTS rule 15).
"""

import argparse
import hashlib
import io
import json
import os
import random
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from run_jobs import Job, Slots, run_jobs  # noqa: E402

NAME = "check-wasm-emit"
TRANSLATOR = ROOT / "translator"
RELEASE = ROOT / "build" / "cargo" / "release"
EMIT = RELEASE / "ristar-wasm-emit"
TRANSLATE = RELEASE / "ristar-translate"
HARNESS = ROOT / "tests" / "translator" / "wasm" / "harness.mjs"
CONSTRUCTS = ROOT / "tests" / "translator" / "wasm" / "constructs.c"
WORK = ROOT / "build" / "work" / "wasm-emit"
INCLUDE = ROOT / "src" / "platform"
ROM = ROOT / "rom" / "ristar.md"
GAME_GEN = ROOT / "build" / "gen"
MAIN_MODULE_UNITS = ("gen_cycles.c",)
Z80_DRIVER = Path("z80") / "z80_driver.c"
EMCC_COMPILE = ["-O2", "-mtail-call", "-fPIC", "-fvisibility=hidden"]
EMCC_LINK = ["-O2", "-mtail-call", "-sSIDE_MODULE=2"]
M68K_EXPORTS = ["m68k_functab", "m68k_functab_len"]
Z80_EXPORTS = ["z80_driver_image"]
JOBS = 4

ROUTINES = 300
ROUTINE_SPACING = 0x80
ROUTINE_BODY = 0x78
ROUTINE_BASE = 0x1000
SEGMENT_BASE = 0xFF8000
SEGMENT_SIZE = 0x100
CRAFTED_ROUNDS = 40
CRAFTED_SEED = 20261219


class Results:
    def __init__(self):
        self.failures = []

    def fail(self, text):
        self.failures.append(text)
        print(f"failure: {text}")

    def expect(self, condition, text):
        if not condition:
            self.fail(text)
        return condition


def run(args, **kwargs):
    return subprocess.run([str(a) for a in args], capture_output=True, text=True, check=False, **kwargs)


def build_binaries():
    result = run(["cargo", "build", "--release", "--quiet", "-j4", "-p", "wasm-emit",
                  "--bin", "ristar-wasm-emit", "-p", "m68k-translate", "--bin", "ristar-translate"],
                 cwd=TRANSLATOR)
    return result.returncode == 0 and EMIT.exists() and TRANSLATE.exists()


def units_of(gen):
    """The side module's units: the gen directory's C but the main module's, then the Z80
    driver when there is one."""
    units = [path for path in sorted(gen.glob("*.c")) if path.name not in MAIN_MODULE_UNITS]
    if (gen / Z80_DRIVER).exists():
        units.append(gen / Z80_DRIVER)
    return units


def exports_of(gen):
    return M68K_EXPORTS + (Z80_EXPORTS if (gen / Z80_DRIVER).exists() else [])


def emit(gen, out, threads, expect_error=False):
    started = time.monotonic()
    args = [EMIT, "--gen", gen, "--include", INCLUDE, "--out", out, "--validate",
            "--threads", threads]
    for name in MAIN_MODULE_UNITS:
        if (gen / name).exists():
            args += ["--exclude", name]
    if (gen / Z80_DRIVER).exists():
        args += ["--unit", gen / Z80_DRIVER]
    for name in exports_of(gen):
        args += ["--export", name]
    result = run(args)
    seconds = time.monotonic() - started
    if result.returncode != 0 and not expect_error:
        print(result.stderr.strip()[-2000:])
    return result, seconds


def tree_hash(paths, extra):
    digest = hashlib.sha256(" ".join(extra).encode())
    for path in paths:
        digest.update(path.name.encode())
        digest.update(path.read_bytes())
    return digest.hexdigest()[:16]


def emcc_module(gen, cache_dir):
    """Builds (or reuses) emcc's side module of the C in `gen`."""
    exported = "-sEXPORTED_FUNCTIONS=" + ",".join("_" + name for name in exports_of(gen))
    units = units_of(gen)
    headers = sorted(gen.glob("*.h")) + sorted(INCLUDE.glob("*.h"))
    key = tree_hash(units + headers, EMCC_COMPILE + EMCC_LINK + [exported])
    out = cache_dir / f"emcc-{key}.wasm"
    if out.exists():
        return out, 0.0, True
    objects = cache_dir / "obj"
    shutil.rmtree(objects, ignore_errors=True)
    objects.mkdir(parents=True)
    started = time.monotonic()
    jobs = []
    for source in units:
        command = " ".join(["emcc", *EMCC_COMPILE, "-w", f"-I{INCLUDE}", f"-I{gen}", "-c", str(source),
                            "-o", str(objects / f"{source.stem}.o")])
        jobs.append(Job(name=source.stem, command=command, weight_mb=600,
                        cost=source.stat().st_size))
    failed = run_jobs(jobs, cache_dir / "logs", slots=Slots(parallel=JOBS), out=io.StringIO())
    if failed:
        return None, time.monotonic() - started, False
    link = run(["emcc", *EMCC_LINK, exported, *sorted(objects.glob("*.o")), "-o", out])
    if link.returncode != 0:
        print(link.stderr.strip()[-2000:])
        return None, time.monotonic() - started, False
    for stale in cache_dir.glob("emcc-*.wasm"):
        if stale != out:
            stale.unlink()
    shutil.rmtree(objects, ignore_errors=True)
    return out, time.monotonic() - started, False


def z80_entries(gen):
    """The Z80 addresses z80_driver_run dispatches on."""
    driver = gen / Z80_DRIVER
    if not driver.exists():
        return []
    return sorted({int(value, 16) for value in re.findall(r"^\s+case 0x([0-9A-Fa-f]+)u?:", driver.read_text(), re.M)})


def harness(label, reference, candidate, rom, seconds, seed, gen, patches=()):
    config = WORK / f"{label}-harness.json"
    config.write_text(json.dumps({
        "reference": str(reference), "candidate": str(candidate), "rom": str(rom),
        "ramPatches": [{"address": address, "file": str(path)} for address, path in patches],
        "seed": seed, "seconds": seconds, "budget": 400, "z80Entries": z80_entries(gen),
        "z80PerRound": 64,
    }))
    result = run(["node", "--stack-size=4000", HARNESS, config])
    if result.returncode != 0:
        print(result.stderr.strip()[-2000:])
        return None
    return json.loads(result.stdout.strip().splitlines()[-1])


def report_harness(results, label, report, expect_z80):
    if report is None:
        results.fail(f"{label}: the harness failed")
        return
    outcomes = " ".join(f"{k}={v}" for k, v in sorted(report["outcomes"].items()))
    print(f"{label}: functions={report['functions']} runs={report['runs']} "
          f"states_per_function={report['minStatesPerFunction']}..{report['maxStatesPerFunction']} "
          f"z80_runs={report['z80Runs']} z80_entries_reached={report['z80EntriesReached']} "
          f"runtime_calls={report['runtimeCalls']} {outcomes} seconds={report['seconds']}")
    for key in ("exportsEqual", "importsEqual", "functabEqual", "z80ImageEqual", "romUnchanged"):
        results.expect(report[key], f"{label}: {key} is false")
    if expect_z80:
        results.expect(report["z80"] and report["z80Runs"] > 0, f"{label}: z80_driver_run did not run")
    if report["mismatchingRuns"]:
        kinds = " ".join(f"{k}={v}" for k, v in sorted(report["mismatchKinds"].items()))
        results.fail(f"{label}: {report['mismatchingRuns']} mismatching runs ({kinds})")
        for mismatch in report["mismatches"]:
            print(f"  mismatch function={mismatch['function']} state={mismatch['state']} "
                  f"kind={mismatch['kind']}")
    results.expect(report["functions"] > 0 and report["minStatesPerFunction"] >= 1,
                   f"{label}: not every function ran")


# ---- the crafted image ------------------------------------------------------------------

def crafted_image(directory):
    """Writes rom.bin, ram.bin and db/ for an image of random code, re-drawing every word
    the translator calls an illegal instruction for a number of rounds."""
    rng = random.Random(CRAFTED_SEED)
    rom = bytearray(rng.randrange(256) for _ in range(0x10000))
    rom[0:4] = (0x00FFFE00).to_bytes(4, "big")
    for vector in range(8, 0x100, 4):
        rom[vector:vector + 4] = (0x1F0).to_bytes(4, "big")
    rom[4:8] = (0x200).to_bytes(4, "big")
    rom[0x1F0:0x1F2] = (0x4E73).to_bytes(2, "big")
    rom[0x200:0x206] = bytes.fromhex("4EB8800060FE")
    routines = [ROUTINE_BASE + i * ROUTINE_SPACING for i in range(ROUTINES)]
    for base in routines:
        rom[base + ROUTINE_BODY:base + ROUTINE_BODY + 2] = (0x4E75).to_bytes(2, "big")
    segment = bytearray(rng.randrange(256) for _ in range(SEGMENT_SIZE))
    segment[-2:] = (0x4E75).to_bytes(2, "big")
    (directory / "db").mkdir(parents=True, exist_ok=True)
    (directory / "db" / "entries.txt").write_text("".join(f"{a:04X} crafted\n" for a in routines))
    (directory / "db" / "names.json").write_text('{"functions": {}, "ram": {}}\n')
    illegal = re.compile(r'm68k_trap\(c, 0x([0-9A-F]+)u, "illegal instruction"\)')
    for _ in range(CRAFTED_ROUNDS):
        (directory / "rom.bin").write_bytes(rom)
        (directory / "ram.bin").write_bytes(segment)
        gen = translate_crafted(directory)
        if gen is None:
            return None
        text = "".join(path.read_text() for path in sorted(gen.glob("*.c")))
        for address in sorted({int(a, 16) for a in illegal.findall(text)}):
            offset = (address - ROUTINE_BASE) % ROUTINE_SPACING
            if ROUTINE_BASE <= address < routines[-1] + ROUTINE_SPACING and offset < ROUTINE_BODY:
                rom[address:address + 2] = rng.randrange(0x10000).to_bytes(2, "big")
            elif SEGMENT_BASE <= address < SEGMENT_BASE + SEGMENT_SIZE - 2:
                at = address - SEGMENT_BASE
                segment[at:at + 2] = rng.randrange(0x10000).to_bytes(2, "big")
    (directory / "rom.bin").write_bytes(rom)
    (directory / "ram.bin").write_bytes(segment)
    return translate_crafted(directory)


def translate_crafted(directory):
    result = run([TRANSLATE, "--rom", "rom.bin", "--db", "db", "--out", "gen", "--no-hand",
                  "--quiet", "--segment", f"{SEGMENT_BASE:06X}:ram.bin:ram"], cwd=directory)
    if result.returncode != 0:
        print(result.stderr.strip()[-2000:])
        return None
    return directory / "gen"


def generated_counts(units):
    text = "".join(path.read_text() for path in units)
    return {
        "functions": len(re.findall(r"^void fn_[0-9A-F]{6}\(struct cpu \*c\)$", text, re.M)),
        "instructions": text.count(" INSN(0x"),
        "labels": len(re.findall(r"^\s+L_[0-9A-F]{6}:", text, re.M)),
        "gotos": text.count("goto L_"),
        "tail_calls": text.count("musttail"),
        "switch_cases": len(re.findall(r"^\s+case ", text, re.M)),
    }


# Each planted construct: its text, a piece of the message, and whether the message names
# the function (a preprocessor error has no function).
REFUSALS = {
    "sparse-switch": ("  switch (c->pc) { case 0: case 0x10000: ; }\n", "span 65536 or more", True),
    "nested-case": ("  switch (c->pc) { case 0: { case 1: ; } }\n", "case label outside", True),
    "enum-object": ("  enum e x;\n", "enum types", True),
    "call-through-pointer": ("  ((void (*)(struct cpu *))0)(c);\n", "calls through pointers", True),
    "float": ("  float scale = 1;\n", "float declarations", True),
    "nested-label": ("  { L_nested: ; }\n", "a label inside a nested statement", True),
    "comma": ("  c->d[0] = (c->d[1], c->d[2]);\n", "the comma operator", True),
    "if-directive": ("#if 1\n#endif\n", "directive #if is not supported", False),
}


def refusal_cases(results, crafted_gen):
    """C outside the subset fails, naming the unit, the line and the function."""
    source = sorted(crafted_gen.glob("gen_0*.c"))[0]
    text = source.read_text()
    match = re.search(r"^void (fn_[0-9A-F]{6})\(struct cpu \*c\)\n\{\n", text, re.M)
    if not results.expect(match, "refusals: no function to plant constructs in"):
        return
    function = match.group(1)
    line = text[:match.end()].count("\n") + 1
    for label, (planted, message, names_function) in REFUSALS.items():
        case = WORK / "refusals" / label
        shutil.rmtree(case, ignore_errors=True)
        shutil.copytree(crafted_gen, case)
        (case / source.name).write_text(text[:match.end()] + planted + text[match.end():])
        result, _ = emit(case, case / "out.wasm", 1, expect_error=True)
        expected = f"{source.name}:{line}: " + (f"in {function}: " if names_function else "")
        ok = (result.returncode != 0 and expected in result.stderr and message in result.stderr
              and not (case / "out.wasm").exists())
        results.expect(ok, f"refusal {label}: the error does not name {source.name}:{line} and {function}")
    print(f"refusals: {len(REFUSALS)} constructs planted in {function}, each refused at "
          f"{source.name}:{line}")


def module_part(results, label, gen, rom, seconds, seed, patches=()):
    """Emits `gen`'s side module at 1 and 4 threads, builds emcc's, and runs the harness."""
    rust = WORK / label / "rust.wasm"
    rust.parent.mkdir(parents=True, exist_ok=True)
    single, single_seconds = emit(gen, rust.with_name("rust-1.wasm"), 1)
    multi, multi_seconds = emit(gen, rust, JOBS)
    if not results.expect(single.returncode == 0 and multi.returncode == 0, f"{label}: emitting failed"):
        return
    results.expect("valid=yes" in multi.stdout, f"{label}: our module did not validate")
    results.expect(rust.read_bytes() == rust.with_name("rust-1.wasm").read_bytes(),
                   f"{label}: the module depends on the thread count")
    emcc, emcc_seconds, cached = emcc_module(gen, WORK / label / "emcc")
    if not results.expect(emcc is not None, f"{label}: emcc failed"):
        return
    rust_size = rust.stat().st_size
    emcc_size = emcc.stat().st_size
    counts = " ".join(f"{k}={v}" for k, v in generated_counts(units_of(gen)).items())
    print(f"{label}: {counts}")
    print(f"{label}: ours={rust_size} bytes emcc={emcc_size} bytes ratio={rust_size / emcc_size:.3f} "
          f"emit_seconds threads=1 {single_seconds:.2f} threads={JOBS} {multi_seconds:.2f} "
          f"emcc_seconds={'cached' if cached else f'{emcc_seconds:.1f}'}")
    report = harness(label, emcc, rust, rom, seconds, seed, gen, patches)
    report_harness(results, label, report, (gen / Z80_DRIVER).exists())


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--no-rom", action="store_true", help="run only the ROM-free parts")
    parser.add_argument("--seconds", type=float, default=180, help="harness time on the game")
    parser.add_argument("--crafted-seconds", type=float, default=30, help="harness time on the crafted image")
    parser.add_argument("--constructs-seconds", type=float, default=10,
                        help="harness time on tests/translator/wasm/constructs.c")
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()
    started = time.monotonic()
    results = Results()
    missing = [tool for tool in ("emcc", "node", "cargo") if shutil.which(tool) is None]
    if missing:
        print(f"FAIL: {NAME} {', '.join(missing)} not found; run it in the web shell")
        return 1
    if not build_binaries():
        print(f"FAIL: {NAME} cargo build failed")
        return 1
    WORK.mkdir(parents=True, exist_ok=True)

    crafted_dir = WORK / "crafted"
    shutil.rmtree(crafted_dir / "gen", ignore_errors=True)
    crafted_gen = crafted_image(crafted_dir)
    if crafted_gen is None:
        print(f"FAIL: {NAME} translating the crafted image failed")
        return 1
    module_part(results, "crafted", crafted_gen, crafted_dir / "rom.bin", args.crafted_seconds,
                args.seed, [(SEGMENT_BASE, crafted_dir / "ram.bin")])
    refusal_cases(results, crafted_gen)

    constructs = WORK / "constructs" / "gen"
    shutil.rmtree(constructs, ignore_errors=True)
    constructs.mkdir(parents=True)
    shutil.copy2(CONSTRUCTS, constructs / "gen_000.c")
    module_part(results, "constructs", constructs, crafted_dir / "rom.bin", args.constructs_seconds,
                args.seed)

    parts = "crafted,constructs"
    if not args.no_rom:
        if not ROM.exists() or not (GAME_GEN / "gen.h").exists() or not (GAME_GEN / Z80_DRIVER).exists():
            print(f"FAIL: {NAME} needs {ROM.relative_to(ROOT)} and the game's C in "
                  f"{GAME_GEN.relative_to(ROOT)} (./dev translate)")
            return 1
        gen = WORK / "game" / "gen"
        shutil.rmtree(gen, ignore_errors=True)
        (gen / Z80_DRIVER).parent.mkdir(parents=True)
        for path in [*GAME_GEN.glob("*.c"), *GAME_GEN.glob("*.h")]:
            shutil.copy2(path, gen / path.name)
        shutil.copy2(GAME_GEN / Z80_DRIVER, gen / Z80_DRIVER)
        module_part(results, "game", gen, ROM, args.seconds, args.seed)
        parts += ",game"
    elapsed = time.monotonic() - started
    print(f"time: {elapsed:.1f} s")
    if results.failures:
        print(f"FAIL: {NAME} {len(results.failures)} failures ({results.failures[0]})")
        return 1
    print(f"PASS: {NAME} parts={parts} seconds={elapsed:.0f}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
