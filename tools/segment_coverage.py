#!/usr/bin/env python3
"""What each window of each movie executes, and the smallest set of replays that
executes everything the whole corpus does (docs/notes/test_speed.md, "Core and sample").

    segment_coverage.py measure [--window 600] [--configs sound,held] [--movies a,b]
    segment_coverage.py select  [--out tests/infra/core_segments.txt]
    segment_coverage.py check   [--selection tests/infra/core_segments.txt]
    segment_coverage.py report
    segment_coverage.py which FN [FN...]   the shortest replays that execute each function
    segment_coverage.py cover FN [FN...] [--configs sound] [--out FILE]

measure: runs build/ristar-trace with an instruction dump on every movie of movies/
in each configuration and records, per window of WINDOW frames: the instruction
addresses executed (which gives functions, basic blocks and the statically known
hardware-access instructions), the indirect transfers taken (site -> target, from
the instruction after every jmp/jsr through a register or table, and every rts/rte),
the conditional-branch directions taken (site -> next), and the scenes visited
(game mode word FFEA00 and scene_id FFE57D, sampled every 60 frames).  Each movie's
data is stored in the capture cache (tools/capture_cache.py) keyed on the trace
binary, the ROM, the movie and the arguments, so it is measured once per game.

select: greedy weighted set cover over PREFIX segments (frames 0..N, the only kind
a replay can run until snapshots exist): each step takes the (movie, configuration,
prefix end) that adds the most uncovered elements per added frame.  When snapshots
exist, the same cover runs over windows that start at a snapshot instead.

cover: the same greedy cover restricted to what the corpus executes inside the given
functions (their instructions, hardware accesses, branch directions, and indirect
transfers out of them or into them): the prefixes a check of those functions needs.

check: recomputes the corpus coverage from the cached data and fails when the
selection's coverage is not equal to it on every dimension (a new movie, a longer
movie, or a game change that executes something new).
"""

import argparse
import hashlib
import concurrent.futures
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
sys.path.insert(0, str(TOOLS))
from capture_cache import CaptureCache, make_key  # noqa: E402
from run_jobs import Slots, default_parallel  # noqa: E402

TRACE_BIN = ROOT / "build" / "ristar-trace"
ROM = ROOT / "rom" / "ristar.md"
FUNCTIONS = ROOT / "build" / "gen" / "functions.json"
DECOMP_FUNCTIONS = ROOT / "build" / "gen-decomp" / "functions.json"
CACHE = ROOT / "build" / "cache" / "captures"
DEFAULT_LATEST = ROOT / "build" / "cache" / "coverage-latest"


def latest_directory():
    configured = os.environ.get("RISTAR_COVERAGE_LATEST")
    if configured:
        candidate = Path(configured).resolve()
        try:
            candidate.relative_to(ROOT.resolve())
            return candidate
        except ValueError:
            pass
    return DEFAULT_LATEST


LATEST = latest_directory()
STRATA = ROOT / "tests" / "infra" / "core_strata.txt"
SELECTION = ROOT / "tests" / "infra" / "core_segments.txt"
DIMENSIONS = ("instructions", "functions", "hardware", "indirect", "branches", "scenes")
CONFIG_ARGS = {"sound": [], "held": ["--z80-held"]}
STATE_EVERY = 60
MODE_WORD = 0xEA00
SCENE_BYTE = 0xE57D
FORMAT_VERSION = "segment-coverage 1"

RECORD = re.compile(rb"^\d+ ([0-9A-F]{6}) .* (\d+)$", re.M)


def movie_frames(path):
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        if line.startswith("# frames:"):
            return int(line.split()[2])
    return 3000


def movies_in(directory):
    return sorted(p.stem for p in Path(directory).glob("*.txt") if not p.stem.endswith(".script"))


class Program:
    """Static facts from build/gen/functions.json."""

    def __init__(self, path):
        data = json.loads(Path(path).read_text())["functions"]
        self.function_of = {}
        self.hardware = set()
        self.branch_sites = set()
        self.indirect_sites = set()
        # An rte returns to whatever the interrupt broke into, so its transfers
        # depend on timing alone and are not a coverage element.
        for function in data:
            entry = function["address"]
            for insn in function["instructions"]:
                self.function_of.setdefault(insn["address"], entry)
                if insn["hardware"] != "no":
                    self.hardware.add(insn["address"])
            for edge in function["edges"]:
                if edge["kind"] == "branch":
                    self.branch_sites.add(edge["from"])
            for exit_ in function["exits"]:
                if exit_["kind"] in ("jump", "rts"):
                    self.indirect_sites.add(exit_["site"])
            for call in function["calls"]:
                if call.get("target") is None:
                    self.indirect_sites.add(call["site"])


def interrupt_entries():
    rom = ROM.read_bytes()
    return {int.from_bytes(rom[0x60 + 4 * level:0x64 + 4 * level], "big") & 0xFFFFFF for level in range(1, 8)}


def trace_one(movie, config, frames, window, program_sites, out_dir):
    """Runs the trace binary once; returns per-window element sets.

    A transfer into an interrupt handler follows whatever instruction the
    interrupt broke into, so it is not recorded as that instruction's transfer."""
    indirect_sites, branch_sites = program_sites
    handlers = interrupt_entries()
    command = [str(TRACE_BIN), "--rom", str(ROM), "--movie", f"movies/{movie}.txt",
               "--frames", str(frames), "--trace-dump", "/dev/stdout",
               "--trace-count", str(2 ** 64 - 1), "--trace-cycles",
               "--out", str(out_dir), "--state-every", str(STATE_EVERY)] + CONFIG_ARGS[config]
    windows = [{"pcs": set(), "indirect": set(), "branches": set()}
               for _ in range((frames + window - 1) // window)]
    frame = 0
    previous_cycles = -1
    previous_pc = None
    current = windows[0]
    process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    pending = b""
    while True:
        chunk = process.stdout.read(1 << 22)
        if not chunk:
            break
        chunk = pending + chunk
        cut = chunk.rfind(b"\n") + 1
        pending = chunk[cut:]
        for pc_text, cycles_text in RECORD.findall(chunk, 0, cut):
            cycles = int(cycles_text)
            if cycles < previous_cycles:
                frame += 1
                index = min(frame // window, len(windows) - 1)
                current = windows[index]
            previous_cycles = cycles
            pc = int(pc_text, 16)
            current["pcs"].add(pc)
            if pc in handlers:
                pass
            elif previous_pc in indirect_sites:
                current["indirect"].add((previous_pc, pc))
            elif previous_pc in branch_sites:
                current["branches"].add((previous_pc, pc))
            previous_pc = pc
    err = process.stderr.read().decode(errors="replace")
    code = process.wait()
    scenes = [set() for _ in windows]
    for state in sorted((Path(out_dir) / "state").glob("*.bin")):
        number = int(state.stem)
        ram = state.read_bytes()[:0x10000]
        mode = (ram[MODE_WORD] << 8) | ram[MODE_WORD + 1]
        scenes[min(number // window, len(windows) - 1)].add((mode, ram[SCENE_BYTE]))
    return code, err, frame, windows, scenes


def encode(windows, scenes):
    return json.dumps({"windows": [
        {"pcs": sorted(w["pcs"]), "indirect": sorted(w["indirect"]),
         "branches": sorted(w["branches"]), "scenes": sorted(s)}
        for w, s in zip(windows, scenes)]}, separators=(",", ":")).encode()


def key_for(movie, config, window):
    return make_key("segment-coverage", {"trace": TRACE_BIN, "rom": ROM, "movie": ROOT / "movies" / f"{movie}.txt",
                                         "functions": FUNCTIONS, "tool": Path(__file__).resolve()},
                    [FORMAT_VERSION, "--window", window, "--config", config, "--state-every", STATE_EVERY])


def movie_digest(movie):
    return hashlib.sha256((ROOT / "movies" / f"{movie}.txt").read_bytes()).hexdigest()


def latest_path(movie, config):
    return LATEST / f"{movie}-{config}-{movie_digest(movie)[:16]}.json"


def keep_latest(movie, config, key_text, data):
    """The newest measurement of this checkout's trace binary and tool, for the fast
    checks: a game rebuild must not force a 30-minute measurement inside a 5-minute
    suite."""
    LATEST.mkdir(parents=True, exist_ok=True)
    target = latest_path(movie, config)
    temporary = target.with_suffix(f".tmp{os.getpid()}")
    temporary.write_bytes(json.dumps({"key": key_text}).encode() + b"\n" + data)
    os.replace(temporary, target)


def load_latest(movie, config):
    path = latest_path(movie, config)
    if not path.exists():
        return None, None
    header, _, data = path.read_bytes().partition(b"\n")
    return json.loads(header)["key"], json.loads(data)


def load_or_measure(cache, movie, config, window, program, slots, log):
    frames = movie_frames(ROOT / "movies" / f"{movie}.txt")
    key, key_text = key_for(movie, config, window)
    with cache.locked(key):
        entry = cache.open(key)
        if entry is not None and entry.has("coverage.json"):
            data = entry.read("coverage.json")
            keep_latest(movie, config, key_text, data)
            return json.loads(data), frames, "cached"
        with tempfile.TemporaryDirectory(dir=ROOT / "build") as out_dir, slots.hold(300, frames):
            code, err, last_frame, windows, scenes = trace_one(
                movie, config, frames, window, (program.indirect_sites, program.branch_sites), out_dir)
        if code != 0:
            log(f"{movie} {config}: the trace run stopped (exit {code}): {err.strip()[-200:]}")
            return None, frames, "failed"
        data = encode(windows, scenes)
        cache.store(key, key_text, {"coverage.json": data}, replace=True)
        keep_latest(movie, config, key_text, data)
        return json.loads(data), frames, "measured"


def elements(window, program):
    pcs = window["pcs"]
    return {
        "instructions": {("i", pc) for pc in pcs},
        "functions": {("f", program.function_of[pc]) for pc in pcs if pc in program.function_of},
        "hardware": {("h", pc) for pc in pcs if pc in program.hardware},
        "indirect": {("j", a, b) for a, b in window["indirect"]},
        "branches": {("b", a, b) for a, b in window["branches"]},
        "scenes": {("s", m, s) for m, s in window["scenes"]},
    }


def measure_in_process(movie, config, window):
    """One movie in its own process: the trace parse is pure Python and would
    otherwise share one interpreter lock with every other movie."""
    lines = []
    data, frames, how = load_or_measure(CaptureCache(CACHE), movie, config, window, Program(FUNCTIONS),
                                        Slots(1), lines.append)
    return data, frames, how, lines


def gather(args):
    program = Program(FUNCTIONS)
    movies = args.movies.split(",") if args.movies else movies_in(ROOT / "movies")
    configs = args.configs.split(",")
    pairs = sorted(((m, c) for m in movies for c in configs),
                   key=lambda pair: -movie_frames(ROOT / "movies" / f"{pair[0]}.txt"))
    results = {}
    with concurrent.futures.ProcessPoolExecutor(args.jobs) as pool:
        futures = {pair: pool.submit(measure_in_process, pair[0], pair[1], args.window) for pair in pairs}
        for pair in pairs:
            data, frames, how, lines = futures[pair].result()
            for line in lines:
                print(line, flush=True)
            results[pair] = (data, frames, how)
    return program, results


def gather_latest(args):
    """The newest stored measurement of the current version of every movie whose
    key matches this checkout's trace binary and segment_coverage.py bytes."""
    program = Program(FUNCTIONS)
    movies = args.movies.split(",") if args.movies else movies_in(ROOT / "movies")
    results, stale = {}, []
    for movie in movies:
        path = ROOT / "movies" / f"{movie}.txt"
        for config in args.configs.split(","):
            stored_key, data = load_latest(movie, config)
            _, expected_key_text = key_for(movie, config, args.window)
            if stored_key is None:
                stale.append(f"stale: {movie} ({config}) has no coverage measurement "
                             "in its current version; run ./dev core-measure")
                results[(movie, config)] = (None, movie_frames(path), "missing")
            elif stored_key != expected_key_text:
                stale.append(f"stale: {movie} ({config}) measurement key does not match "
                             "this checkout's trace binary and tool; run ./dev core-measure")
                results[(movie, config)] = (None, movie_frames(path), "stale")
            else:
                results[(movie, config)] = (data, movie_frames(path), "latest")
    return program, results, stale


def which(args):
    """For each function, every movie and configuration that executes it, with the
    shortest prefix that does (from the newest measurement of each movie): the
    replays a per-candidate gate needs, shortest first."""
    program = Program(FUNCTIONS)
    _, results, stale = gather_latest(args)
    wanted = [int(text, 16) for text in args.functions]
    found = {fn: [] for fn in wanted}
    for (movie, config), (data, frames, _) in sorted(results.items()):
        if data is None:
            continue
        for index, item in enumerate(data["windows"]):
            executed = {program.function_of.get(pc) for pc in item["pcs"]}
            for fn in wanted:
                if fn in executed and not any(m == movie and c == config for m, c, _ in found[fn]):
                    found[fn].append((movie, config, min((index + 1) * args.window, frames)))
    for line in stale:
        print(line)
    for fn in wanted:
        replays = sorted(found[fn], key=lambda r: r[2])
        text = " ".join(f"{m}/{c}:{f}" for m, c, f in replays) or "none (no movie executes it)"
        print(f"{fn:06X} {text}")
    return 0


def function_elements(sets, program, wanted):
    """The part of a prefix's coverage that lies inside the wanted functions: their
    instructions, hardware accesses and branch directions, and every indirect
    transfer out of them or into their entries."""
    inside = lambda pc: program.function_of.get(pc) in wanted
    picked = {d: set() for d in DIMENSIONS}
    for d in ("instructions", "hardware"):
        picked[d] = {e for e in sets[d] if inside(e[1])}
    picked["functions"] = {e for e in sets["functions"] if e[1] in wanted}
    picked["branches"] = {e for e in sets["branches"] if inside(e[1])}
    picked["indirect"] = {e for e in sets["indirect"] if inside(e[1]) or e[2] in wanted}
    return picked


def cover(args):
    """The prefixes that together execute everything the corpus executes inside the
    given functions (tools/core_plan.py --core reads the result): the replays a
    per-function gate needs, from the newest measurement of each movie."""
    program = Program(FUNCTIONS)
    _, results, stale = gather_latest(args)
    for line in stale:
        print(line, file=sys.stderr)
    if stale:
        return 1
    wanted = {int(text, 16) for text in args.functions}
    _, candidates = corpus_and_prefixes(program, results, args.window)
    candidates = [(m, c, end, function_elements(sets, program, wanted)) for m, c, end, sets in candidates]
    corpus = {d: set() for d in DIMENSIONS}
    for _, _, _, sets in candidates:
        for d in DIMENSIONS:
            corpus[d] |= sets[d]
    chosen = greedy(corpus, candidates)
    covered = coverage_of(chosen, candidates)
    parts = " ".join(f"{d}={len(covered[d])}/{len(corpus[d])}" for d in DIMENSIONS if corpus[d])
    names = " ".join(f"{fn:06X}" for fn in sorted(wanted))
    lines = [f"# Prefixes covering what the corpus executes inside {names} "
             f"(tools/segment_coverage.py cover, configs {args.configs}): {parts}"]
    lines += [f"{m} {c} {f}" for (m, c), f in sorted(chosen.items())]
    text = "\n".join(lines) + "\n"
    if args.out == str(SELECTION):
        sys.stdout.write(text)
    else:
        Path(args.out).write_text(text)
    print(f"cover {names}: prefixes={len(chosen)} frames={sum(chosen.values())} {parts}", file=sys.stderr)
    return 0


def write_strata(results, window):
    """The scene each window spends most of its sampled states in, for the sample's strata."""
    lines = ["# MOVIE CONFIG WINDOW SCENE: the stratum of each window of the corpus (tools/core_plan.py);",
             "# SCENE is the lowest (game mode word FFEA00, scene byte FFE57D) pair sampled in the window.",
             "# Written by tools/segment_coverage.py select."]
    for (movie, config), (data, _, _) in sorted(results.items()):
        if data is None:
            continue
        for index, item in enumerate(data["windows"]):
            scenes = item["scenes"]
            scene = "%04X:%02X" % tuple(scenes[0]) if scenes else "-"
            lines.append(f"{movie} {config} {index} {scene}")
    STRATA.write_text("\n".join(lines) + "\n")


def prefix_sets(data, program):
    """Cumulative element sets per prefix (windows 0..k), per dimension."""
    total = {d: set() for d in DIMENSIONS}
    prefixes = []
    for window in data["windows"]:
        for dimension, items in elements(window, program).items():
            total[dimension] |= items
        prefixes.append({d: set(v) for d, v in total.items()})
    return prefixes


def corpus_and_prefixes(program, results, window):
    corpus = {d: set() for d in DIMENSIONS}
    candidates = []
    for (movie, config), (data, frames, _) in sorted(results.items()):
        if data is None:
            continue
        prefixes = prefix_sets(data, program)
        for k, sets in enumerate(prefixes):
            end = min((k + 1) * window, frames)
            candidates.append((movie, config, end, sets))
        for d in DIMENSIONS:
            corpus[d] |= prefixes[-1][d]
    return corpus, candidates


def greedy(corpus, candidates):
    uncovered = set().union(*(corpus[d] for d in DIMENSIONS))
    unions = [(movie, config, end, set().union(*(sets[d] for d in DIMENSIONS)))
              for movie, config, end, sets in candidates]
    chosen = {}
    while uncovered:
        best = None
        for movie, config, end, union in unions:
            have = chosen.get((movie, config), 0)
            if end <= have:
                continue
            gain = len(union & uncovered)
            if not gain:
                continue
            score = gain / (end - have)
            if best is None or score > best[0]:
                best = (score, movie, config, end, union)
        if best is None:
            break
        _, movie, config, end, union = best
        chosen[(movie, config)] = end
        uncovered -= union
    return chosen


def coverage_of(selection, candidates):
    covered = {d: set() for d in DIMENSIONS}
    for movie, config, end, sets in candidates:
        if selection.get((movie, config)) == end:
            for d in DIMENSIONS:
                covered[d] |= sets[d]
    return covered


def read_selection(path):
    selection = {}
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        line = line.split("#", 1)[0].strip()
        if line:
            movie, config, frames = line.split()
            selection[(movie, config)] = int(frames)
    return selection


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("command", choices=("measure", "select", "check", "report", "which", "cover"))
    parser.add_argument("functions", nargs="*", help="for which and cover: function entry addresses (hex)")
    parser.add_argument("--window", type=int, default=600)
    parser.add_argument("--configs", default="sound,held")
    parser.add_argument("--movies")
    parser.add_argument("--jobs", type=int, default=default_parallel())
    parser.add_argument("--out", default=str(SELECTION))
    parser.add_argument("--selection", default=str(SELECTION))
    args = parser.parse_args(argv)

    if args.command == "which":
        return which(args)
    if args.command == "cover":
        globals()["FUNCTIONS"] = DECOMP_FUNCTIONS
        return cover(args)
    if args.command == "check":
        program, results, stale = gather_latest(args)
    else:
        program, results = gather(args)
        stale = []
    failed = [k for k, v in results.items() if v[0] is None]
    for (movie, config), (_, frames, how) in sorted(results.items()):
        print(f"coverage {movie} {config} frames={frames} {how}")
    if args.command == "measure":
        return 1 if failed else 0
    corpus, candidates = corpus_and_prefixes(program, results, args.window)
    corpus_frames = sum(v[1] for v in results.values())
    if args.command == "select":
        chosen = greedy(corpus, candidates)
        lines = ["# Core segments: prefix replays (movie, configuration, frames) chosen by",
                 "# tools/segment_coverage.py select so that together they execute everything the",
                 f"# corpus executes on: {', '.join(DIMENSIONS)} (window {args.window} frames).",
                 "# Regenerate with ./dev core-select; check-core-selection fails when it is stale."]
        lines += [f"{m} {c} {f}" for (m, c), f in sorted(chosen.items())]
        Path(args.out).write_text("\n".join(lines) + "\n")
        write_strata(results, args.window)
        selection = chosen
    else:
        selection = read_selection(args.selection)
    covered = coverage_of(selection, candidates)
    core_frames = sum(selection.values())
    parts = [f"{d}={len(covered[d])}/{len(corpus[d])}" for d in DIMENSIONS]
    print(f"core: segments={len(selection)} frames={core_frames} of {corpus_frames} " + " ".join(parts))
    missing = [d for d in DIMENSIONS if covered[d] != corpus[d]]
    if args.command == "check":
        for line in stale:
            print(line)
        if stale:
            print("FAIL: check-core-selection the corpus changed since its coverage was measured; "
                  "run ./dev core-select")
            return 1
        if failed or missing:
            print(f"FAIL: check-core-selection coverage below the corpus on {' '.join(missing) or '-'}"
                  f"{' (unmeasured: ' + ' '.join(f'{m}/{c}' for m, c in failed) + ')' if failed else ''};"
                  " regenerate with ./dev core-select")
            return 1
        print(f"PASS: check-core-selection segments={len(selection)} frames={core_frames} of {corpus_frames}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
