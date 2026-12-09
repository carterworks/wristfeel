#!/usr/bin/env python3
"""Measure and report which functions each input movie executes.

The default measurement streams the game's instruction trace
(`ristar-trace --trace-dump`) and keeps the PC of every instruction, so the
coverage is exactly what the native game ran, including the FF9000 RAM segment.
`measure --reference` instead uses the reference emulator's `--coverage`
bitmap, the mechanism the analysis report and logs/0019 used.

The function list and instruction starts come from tools/worklist.py, so the
numbers are the same kind the analysis report and the work list use.

    python3 tools/movie_coverage.py measure
    python3 tools/movie_coverage.py report --top 50
    python3 tools/movie_coverage.py summary

A movie's length is its `# frames: N` line (3000 when absent).  Results are
cached under build/movies/coverage/<movie>/coverage.bin and only measured
again with --force or when the movie file is newer.
"""

import argparse
import json
import subprocess
import sys
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
DEFAULT_ROM = ROOT / "rom" / "ristar.md"
DEFAULT_DB = ROOT / "db"
DEFAULT_REPLACEMENTS = ROOT / "src" / "game" / "replacements.txt"
DEFAULT_CLAIMS = ROOT / "db" / "claims.txt"
DEFAULT_SEGMENT = "FF9000:%s:ff9000" % (ROOT / "build" / "gen" / "ramcode_ff9000.bin")
DEFAULT_TRACE_BIN = ROOT / "build" / "movies" / "bin" / "ristar-trace"
DEFAULT_BIN = ROOT / "build" / "movies" / "bin" / "refemu"
DEFAULT_OUT = ROOT / "build" / "movies" / "coverage"
BASE_MOVIES = ("idle", "level1")


def movie_frames(path):
    try:
        with open(path, "r", encoding="utf-8") as source:
            for line in source:
                if line.startswith("# frames:"):
                    return int(line.split(":", 1)[1])
    except OSError:
        pass
    return 3000


def movies_in(directory):
    names = sorted(path.stem for path in Path(directory).glob("*.txt")
                   if not path.stem.endswith(".script"))
    order = [name for name in BASE_MOVIES if name in names]
    order.extend(name for name in names if name not in BASE_MOVIES)
    return order


def measure_one(binary, rom, movie, name, frames, out):
    directory = out / name
    directory.mkdir(parents=True, exist_ok=True)
    command = [str(binary), "--rom", str(rom), "--movie", str(movie),
               "--frames", str(frames), "--coverage", "--out", str(directory)]
    result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode != 0:
        return result.returncode, result.stderr.strip()
    return 0, ""


TRACE_ADDRESS_SPACE = 0x1000000


def measure_trace(binary, rom, movie, name, frames, out):
    directory = out / name
    directory.mkdir(parents=True, exist_ok=True)
    coverage = bytearray(TRACE_ADDRESS_SPACE)
    command = [str(binary), "--rom", str(rom), "--movie", str(movie),
               "--frames", str(frames), "--trace-dump", "/dev/stdout",
               "--trace-count", str(2 ** 64 - 1)]
    seen = 0
    next_report = 10000000
    with open(directory / "trace.err", "wb") as errors:
        process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=errors)
        pending = b""
        while True:
            chunk = process.stdout.read(1 << 22)
            if not chunk:
                break
            pending += chunk
            lines = pending.split(b"\n")
            pending = lines.pop()
            for line in lines:
                fields = line.split(b" ", 3)
                if len(fields) >= 2:
                    coverage[int(fields[1], 16)] = 1
                    seen += 1
            if seen >= next_report:
                print("coverage %s traced=%d" % (name, seen), file=sys.stderr)
                next_report += 10000000
        if pending:
            fields = pending.split(b" ", 3)
            if len(fields) >= 2:
                coverage[int(fields[1], 16)] = 1
                seen += 1
        code = process.wait()
    with open(directory / "coverage.bin", "wb") as handle:
        handle.write(coverage)
    error = (directory / "trace.err").read_text(encoding="utf-8", errors="replace").strip()
    return code, "instructions=%d %s" % (seen, error)


def measure(args):
    if args.reference:
        runner = Path(args.binary or DEFAULT_BIN)
        trace_binary = None
    else:
        trace_binary = Path(args.binary or DEFAULT_TRACE_BIN)
        runner = trace_binary
    if not runner.is_file():
        print("FAIL: movie-coverage missing binary %s" % runner)
        return 1
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    names = [args.movie] if args.movie else movies_in(args.movies)
    if not names:
        print("FAIL: movie-coverage no movies")
        return 1
    failures = 0
    for name in names:
        movie = Path(args.movies) / (name + ".txt")
        frames = movie_frames(movie)
        path = out / name / "coverage.bin"
        if (not args.force and path.is_file()
                and path.stat().st_mtime >= movie.stat().st_mtime):
            print("coverage %s frames=%d cached" % (name, frames))
            continue
        if trace_binary:
            code, detail = measure_trace(trace_binary, Path(args.rom), movie,
                                         name, frames, out)
        else:
            code, detail = measure_one(runner, Path(args.rom), movie, name,
                                       frames, out)
        if code != 0:
            print("coverage %s frames=%d stopped exit=%d %s"
                  % (name, frames, code, detail))
            if not trace_binary:
                failures += 1
            continue
        print("coverage %s frames=%d %s %s"
              % (name, frames, "traced" if trace_binary else "measured", detail))
    return 1 if failures else 0


def analyse(args):
    sys.path.insert(0, str(TOOLS))
    import worklist

    namespace = argparse.Namespace(
        rom=args.rom, db=args.db, segment=[args.segment],
        replacements=args.replacements, claims=args.claims,
        coverage=[], functions=None,
    )
    base = worklist.load(namespace)
    starts = set()
    for function in base.analysis.functions.values():
        starts.update(function.insn_lengths)
    names = movies_in(args.movies)
    rows = []
    union = set()
    union_functions = set()
    for name in names:
        directory = Path(args.coverage) / name
        if not (directory / "coverage.bin").is_file():
            print("warning: coverage %s: no coverage.bin (run measure)" % name,
                  file=sys.stderr)
            continue
        covered = worklist.read_coverage([str(directory)])
        covered_starts = covered & starts
        record = worklist.Worklist(base.analysis, base.image, base.replacements,
                                   [], covered, "")
        functions = {entry for entry in base.analysis.functions
                     if record.record(entry).executed}
        new_functions = functions - union_functions
        new_starts = covered_starts - union
        union |= covered_starts
        union_functions |= functions
        rows.append({
            "movie": name,
            "frames": movie_frames(Path(args.movies) / (name + ".txt")),
            "functions": len(functions),
            "instructions": len(covered_starts),
            "new_functions": len(new_functions),
            "new_instructions": len(new_starts),
            "cumulative_functions": len(union_functions),
            "cumulative_instructions": len(union),
        })
    record = worklist.Worklist(base.analysis, base.image, base.replacements,
                               [], union, "")
    never = []
    ram_functions = 0
    for entry, function in base.analysis.functions.items():
        item = record.record(entry)
        if item.ram:
            ram_functions += 1
            continue
        if item.executed:
            continue
        never.append({
            "addr": "%06X" % entry,
            "name": function.name,
            "bytes": item.bytes,
            "insns": item.insns,
        })
    never.sort(key=lambda item: (-item["bytes"], -item["insns"], item["addr"]))
    return {
        "movies": rows,
        "union": {"functions": len(union_functions),
                  "instructions": len(union)},
        "total_functions": len(base.analysis.functions),
        "ram_functions": ram_functions,
        "never": never[:args.top],
    }


def report_lines(report):
    lines = ["%-14s %6s %9s %12s %7s %8s %9s" %
             ("movie", "frames", "functions", "instructions", "new_fn",
              "new_insn", "cumul_fn")]
    for row in report["movies"]:
        lines.append("%-14s %6d %9d %12d %7d %8d %9d" %
                     (row["movie"], row["frames"], row["functions"],
                      row["instructions"], row["new_functions"],
                      row["new_instructions"], row["cumulative_functions"]))
    lines.append("union: functions=%d instructions=%d of %d functions; "
                 "%d RAM-segment functions are not listed as never executed"
                 % (report["union"]["functions"],
                    report["union"]["instructions"],
                    report["total_functions"], report["ram_functions"]))
    return lines


def baseline_union(report):
    baseline = [row for row in report["movies"] if row["movie"] in BASE_MOVIES]
    if not baseline:
        return 0, 0
    return (baseline[-1]["cumulative_functions"],
            baseline[-1]["cumulative_instructions"])


def summary_lines(report):
    before_functions, before_instructions = baseline_union(report)
    lines = ["coverage: movies=%d functions=%d->%d instructions=%d->%d"
             % (len(report["movies"]),
                before_functions, report["union"]["functions"],
                before_instructions, report["union"]["instructions"])]
    for row in report["movies"]:
        lines.append("coverage %s frames=%d functions=%d instructions=%d "
                     "new_functions=%d new_instructions=%d"
                     % (row["movie"], row["frames"], row["functions"],
                        row["instructions"], row["new_functions"],
                        row["new_instructions"]))
    return lines


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--movies", default=str(ROOT / "movies"))
    parser.add_argument("--coverage", default=str(DEFAULT_OUT))
    parser.add_argument("--rom", default=str(DEFAULT_ROM))
    parser.add_argument("--db", default=str(DEFAULT_DB))
    parser.add_argument("--replacements", default=str(DEFAULT_REPLACEMENTS))
    parser.add_argument("--claims", default=str(DEFAULT_CLAIMS))
    parser.add_argument("--segment", default=DEFAULT_SEGMENT)
    subparsers = parser.add_subparsers(dest="command", required=True)

    measure_parser = subparsers.add_parser("measure")
    measure_parser.add_argument("--binary", default=None,
                                help="trace or reference binary (default: "
                                     "build/movies/bin/ristar-trace)")
    measure_parser.add_argument("--reference", action="store_true",
                                help="use the reference emulator's --coverage "
                                     "bitmap instead of the game trace")
    measure_parser.add_argument("--out", default=str(DEFAULT_OUT))
    measure_parser.add_argument("--movie", default=None)
    measure_parser.add_argument("--force", action="store_true")

    report_parser = subparsers.add_parser("report")
    report_parser.add_argument("--json", default=None)
    report_parser.add_argument("--top", type=int, default=50)

    summary_parser = subparsers.add_parser("summary")
    summary_parser.add_argument("--json", default=None)

    args = parser.parse_args()

    if args.command == "measure":
        return measure(args)
    if args.command == "summary":
        path = args.json or (Path(args.coverage) / "report.json")
        try:
            report = json.loads(Path(path).read_text(encoding="utf-8"))
        except (OSError, ValueError):
            print("coverage: no cached report at %s" % path)
            return 0
        for line in summary_lines(report):
            print(line)
        return 0

    report = analyse(args)
    for line in report_lines(report):
        print(line)
    if args.top:
        print("largest functions never executed by any movie:")
        for item in report["never"]:
            print("  %s bytes=%d insns=%d %s" %
                  (item["addr"], item["bytes"], item["insns"], item["name"]))
    target = args.json or (Path(args.coverage) / "report.json")
    Path(target).parent.mkdir(parents=True, exist_ok=True)
    Path(target).write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
