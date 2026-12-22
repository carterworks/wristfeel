#!/usr/bin/env python3
"""check-web-side-emcc: the two-module web build runs frame for frame like native.

The platform main module (build/web-side/ristar-main.mjs) loads the emcc game side
module (build/web-side/ristar-game.wasm) at start-up and runs headless in node on
the movies and frame counts web-check takes its references from; every frame's
hashes (picture, RAM, VRAM, CRAM, VSRAM, registers) must equal the native
build/ristar-headless run. Before that, the module boundary is checked: every
symbol the side module imports is exported by the main module and every symbol the
main module takes from the side module is exported by it.
"""

import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import wasm_abi  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
NATIVE = ROOT / "build" / "ristar-headless"
ROM = ROOT / "rom" / "ristar.md"
MAIN_JS = ROOT / "build" / "web-side" / "ristar-main.mjs"
MAIN_WASM = ROOT / "build" / "web-side" / "ristar-main.wasm"
GAME_WASM = ROOT / "build" / "web-side" / "ristar-game.wasm"
RUNNER = ROOT / "tests" / "web" / "side_run.mjs"
COMPARE = ROOT / "tools" / "compare_runs.py"
RUNS = ROOT / "build" / "web-run" / "web-side-emcc"
MOVIES = (("idle", 1600), ("level1", 2100))
COLUMNS = "fb,ram,vram,cram,vsram,regs"
LOADER_PROVIDED = {"memory", "__indirect_function_table", "__stack_pointer",
                   "__memory_base", "__table_base"}
SYMBOL_MODULES = {"env", "GOT.mem", "GOT.func"}


class CheckFailure(Exception):
    pass


def require_inputs():
    for path, hint in ((NATIVE, "the shared build tree has no native build"),
                       (ROM, "no ROM"),
                       (MAIN_JS, "run ./dev web-side-build"),
                       (GAME_WASM, "run ./dev web-side-build")):
        if not path.is_file():
            raise CheckFailure("missing %s (%s)" % (path.relative_to(ROOT), hint))
    game_built = GAME_WASM.stat().st_mtime
    for generated in (ROOT / "build" / "gen").rglob("*.c"):
        if generated.stat().st_mtime > game_built:
            raise CheckFailure("%s changed after the side module was linked"
                               % generated.relative_to(ROOT))


def check_boundary():
    main = wasm_abi.read_module(MAIN_WASM)
    game = wasm_abi.read_module(GAME_WASM)
    main_exports = {name for name, _, _ in main["exports"]}
    game_exports = {name for name, _, _ in game["exports"]}
    game_imports = {name for module, name, _, _ in game["imports"]
                    if module in SYMBOL_MODULES and name not in LOADER_PROVIDED}
    main_imports = {name for module, name, _, _ in main["imports"]
                    if module in ("GOT.mem", "GOT.func")}
    unresolved = sorted(game_imports - main_exports)
    if unresolved:
        raise CheckFailure("side module imports what the main module does not export: %s"
                           % ",".join(unresolved))
    missing = sorted(main_imports - game_exports)
    if missing:
        raise CheckFailure("main module needs what the side module does not export: %s"
                           % ",".join(missing))
    return len(game_imports), len(main_imports)


def run(command, log):
    with open(log, "w", encoding="utf-8") as output:
        status = subprocess.run(command, cwd=ROOT, stdout=output, stderr=subprocess.STDOUT)
    if status.returncode != 0:
        tail = log.read_text(encoding="utf-8", errors="replace").splitlines()[-5:]
        raise CheckFailure("%s exited %d: %s" % (Path(command[0]).name, status.returncode,
                                                 " | ".join(tail)))


def compared_frames(report):
    counts = {}
    for line in report.splitlines():
        column, _, fields = line.partition(": ")
        values = dict(field.split("=", 1) for field in fields.split() if "=" in field)
        if "compared" in values:
            counts[column] = (int(values["compared"]), int(values["equal"]))
    return counts


def check_movie(movie, frames):
    native_out = RUNS / ("native-%s-%d" % (movie, frames))
    side_out = RUNS / ("side-%s-%d" % (movie, frames))
    game_args = ["--rom", str(ROM), "--movie", str(ROOT / "movies" / (movie + ".txt")),
                 "--frames", str(frames)]
    run([str(NATIVE)] + game_args + ["--out", str(native_out)],
        RUNS / ("native-%s.log" % movie))
    start = time.monotonic()
    run(["node", str(RUNNER), str(MAIN_JS), str(GAME_WASM), "--"] + game_args
        + ["--out", str(side_out)], RUNS / ("side-%s.log" % movie))
    side_seconds = time.monotonic() - start
    result = subprocess.run(["python3", str(COMPARE), str(native_out), str(side_out),
                             "--require", COLUMNS, "--name", "web-side-%s-%d" % (movie, frames)],
                            cwd=ROOT, capture_output=True, text=True)
    counts = compared_frames(result.stdout)
    for column in COLUMNS.split(","):
        compared, equal = counts.get(column, (0, 0))
        if compared != frames:
            raise CheckFailure("movie=%s compared %d of %d frames in %s"
                               % (movie, compared, frames, column))
        if equal != frames:
            first = [line for line in result.stdout.splitlines() if line.startswith(column + ":")]
            raise CheckFailure("movie=%s %s differs from native: %s" % (movie, column, first[0]))
    if result.returncode != 0:
        raise CheckFailure("movie=%s %s" % (movie, result.stdout.strip().splitlines()[-1]))
    print("movie=%s frames=%d equal=%d side_seconds=%.2f" % (movie, frames, frames, side_seconds))
    return frames


def main():
    try:
        require_inputs()
        side_imports, main_imports = check_boundary()
        print("boundary side_imports=%d main_imports=%d resolved" % (side_imports, main_imports))
        shutil.rmtree(RUNS, ignore_errors=True)
        RUNS.mkdir(parents=True)
        equal = sum(check_movie(movie, frames) for movie, frames in MOVIES)
    except CheckFailure as failure:
        print("FAIL: check-web-side-emcc %s" % failure)
        return 1
    print("PASS: check-web-side-emcc movies=%d frames=%d equal=%d side_imports=%d main_imports=%d"
          % (len(MOVIES), sum(frames for _, frames in MOVIES), equal, side_imports, main_imports))
    return 0


if __name__ == "__main__":
    sys.exit(main())
