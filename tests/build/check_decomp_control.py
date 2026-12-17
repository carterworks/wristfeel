#!/usr/bin/env python3
"""check-decomp-control: a planted hand body in the decompiled build is caught.

The fixture names an accepted function and replaces its body with a jump to a
non-function address.  A scratch headless binary linked from the decompiled
link record with that one object planted must stop with UNKNOWN TARGET and exit
3, while the unplanted decompiled binary completes and the exact records hold
no hand object.
"""

import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REPLACEMENTS = "src/game/replacements.txt"
FIXTURE_DIR = "tests/build/fixtures"
MOVIE = "idle"
FRAMES = 600
PLANT_REL = "build/work/side-build/plant"
EXACT_RECORDS = (
    "build/ristar-headless.objs",
    "build/ristar.objs",
    "build/ristar-trace.objs",
    "build/ristar-trace-defer.objs",
)
PLANTED_ADDRESS = 0xFFFFFF


def accepted_functions():
    path = ROOT / REPLACEMENTS
    names = []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        text = line.strip()
        if not text or text.startswith("#"):
            continue
        fields = text.split()
        if len(fields) == 3:
            names.append("%06X" % (int(fields[0], 16) & 0xFFFFFF))
    return names


def fail(reason):
    print("FAIL: check-decomp-control %s" % reason)
    return 1


def movie_frames(name):
    path = ROOT / "movies" / (name + ".txt")
    for line in path.read_text(encoding="utf-8").splitlines():
        match = re.match(r"#\s*frames:\s*(\d+)", line)
        if match:
            return int(match.group(1))
    return 3000


def count_entries(binary_rel, out_dir, function_name):
    out_dir.mkdir(parents=True, exist_ok=True)
    points = out_dir / "points.txt"
    points.write_text("%s\n" % function_name, encoding="ascii")
    counts = out_dir / "counts.txt"
    if counts.exists():
        counts.unlink()
    env = dict(os.environ, RISTAR_COUNT_PCS=str(points),
               RISTAR_COUNT_OUT=str(counts))
    run_dir = out_dir / "run"
    if run_dir.exists():
        shutil.rmtree(run_dir)
    result = subprocess.run(
        [str(ROOT / binary_rel), "--rom", str(ROOT / "rom" / "ristar.md"),
         "--movie", str(ROOT / "movies" / (MOVIE + ".txt")),
         "--frames", str(FRAMES), "--out", str(run_dir)],
        cwd=ROOT, capture_output=True, text=True, env=env)
    total = 0
    if counts.is_file():
        for line in counts.read_text(encoding="ascii").splitlines():
            pc, records, interrupts, unwinds = line.split()
            if int(pc, 16) == int(function_name, 16):
                total = int(records) + int(unwinds)
    return result, total


def main(argv):
    accepted = accepted_functions()
    fixtures = sorted((ROOT / FIXTURE_DIR).glob("plant_fn_*.patch"))
    if not fixtures:
        return fail("no fixture under %s" % FIXTURE_DIR)
    fixture = fixtures[0]
    match = re.fullmatch(r"plant_fn_([0-9A-Fa-f]{6})\.patch", fixture.name)
    if not match:
        return fail("fixture name %s does not name a function" % fixture.name)
    function_name = match.group(1).upper()
    if function_name not in accepted:
        return fail("fixture plants fn_%s, which is not an accepted function"
                    % function_name)
    frames = min(FRAMES, movie_frames(MOVIE))

    probe_dir = ROOT / PLANT_REL / "probe"
    if probe_dir.exists():
        shutil.rmtree(probe_dir)
    trace_rel = "build/ristar-decomp-trace"
    if not (ROOT / trace_rel).is_file():
        return fail("missing input %s" % trace_rel)
    result, entered = count_entries(trace_rel, probe_dir, function_name)
    if result.returncode != 0:
        return fail("unplanted %s failed on %s: exit %d"
                    % (trace_rel, MOVIE, result.returncode))
    if entered == 0:
        return fail("control cannot fail: function not entered")

    plant_dir = ROOT / PLANT_REL
    source = ROOT / "src" / "game" / "hand" / ("fn_" + function_name) / ("fn_" + function_name + ".c")
    if not source.is_file():
        return fail("missing hand source %s" % source.relative_to(ROOT))
    plant_source = plant_dir / ("fn_" + function_name + ".c")
    shutil.copyfile(source, plant_source)
    patch = subprocess.run(
        ["patch", "-p1", "--batch", "-i", str(fixture)],
        cwd=plant_dir, capture_output=True, text=True)
    if patch.returncode != 0:
        return fail("fixture did not apply: %s" % (patch.stdout + patch.stderr).strip())
    plant_obj_rel = PLANT_REL + "/fn_" + function_name + ".o"
    make = subprocess.run(
        ["make", "--no-print-directory", "-C", str(ROOT), plant_obj_rel],
        cwd=ROOT, capture_output=True, text=True)
    if make.returncode != 0 or not (ROOT / plant_obj_rel).is_file():
        detail = (make.stdout + make.stderr).strip().splitlines()
        return fail("planted object did not compile: %s"
                    % (detail[-1] if detail else "exit %d" % make.returncode))

    record = ROOT / "build" / "ristar-decomp-headless.objs"
    if not record.is_file():
        return fail("missing build/ristar-decomp-headless.objs")
    objects = [line.strip() for line in record.read_text(encoding="utf-8").splitlines()
               if line.strip()]
    marker = "/src/game/hand/fn_%s/" % function_name
    replaced = []
    hits = 0
    for obj in objects:
        if marker in obj:
            hits += 1
            replaced.append(plant_obj_rel)
        else:
            replaced.append(obj)
    if hits != 1:
        return fail("record build/ristar-decomp-headless.objs has %d hand objects "
                    "for fn_%s, want 1" % (hits, function_name))
    scratch = plant_dir / "ristar-decomp-headless-planted"
    temporary = scratch.with_suffix(".tmp")
    cc = os.environ.get("CC", "clang")
    link = subprocess.run(
        [cc, "-g"] + [str(ROOT / obj) for obj in replaced] + ["-lm", "-o", str(temporary)],
        cwd=ROOT, capture_output=True, text=True)
    if link.returncode != 0:
        detail = link.stderr.strip().splitlines()
        return fail("scratch link failed: %s"
                    % (detail[-1] if detail else "exit %d" % link.returncode))
    os.replace(temporary, scratch)

    unplanted_out = plant_dir / "unplanted"
    planted_out = plant_dir / "planted"
    for directory in (unplanted_out, planted_out):
        if directory.exists():
            shutil.rmtree(directory)
        directory.mkdir(parents=True)
    rom = str(ROOT / "rom" / "ristar.md")
    movie = str(ROOT / "movies" / (MOVIE + ".txt"))
    unplanted = subprocess.run(
        [str(ROOT / "build" / "ristar-decomp-headless"), "--rom", rom,
         "--movie", movie, "--frames", str(frames), "--out", str(unplanted_out)],
        cwd=ROOT, capture_output=True, text=True)
    if unplanted.returncode != 0:
        return fail("unplanted headless did not complete: exit %d"
                    % unplanted.returncode)
    planted = subprocess.run(
        [str(scratch), "--rom", rom, "--movie", movie, "--frames", str(frames),
         "--out", str(planted_out)], cwd=ROOT, capture_output=True, text=True)
    if planted.returncode != 3:
        return fail("planted binary exit %d, want 3" % planted.returncode)
    planted_hex = "%06X" % PLANTED_ADDRESS
    target_line = None
    for line in (planted.stdout + "\n" + planted.stderr).splitlines():
        if "UNKNOWN TARGET" in line and planted_hex in line:
            target_line = line.strip()
            break
    if target_line is None:
        return fail("planted binary printed no UNKNOWN TARGET line naming %s"
                    % planted_hex)

    exact_hand_records = 0
    for record_rel in EXACT_RECORDS:
        path = ROOT / record_rel
        if not path.is_file():
            return fail("missing exact link record %s" % record_rel)
        entries = [line.strip() for line in path.read_text(encoding="utf-8").splitlines()
                   if line.strip()]
        if any("/src/game/hand/" in entry or entry.startswith("src/game/hand/")
               for entry in entries):
            exact_hand_records += 1
    if exact_hand_records != 0:
        return fail("%d exact records hold a hand object" % exact_hand_records)

    print("PASS: check-decomp-control planted=%s movie=%s frames=%d entered=%d "
          "unplanted=completed planted=unknown_target_exit3 "
          "exact_records_with_hand_object=%d"
          % (function_name, MOVIE, frames, entered, exact_hand_records))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
