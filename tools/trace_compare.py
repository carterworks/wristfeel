#!/usr/bin/env python3
"""Compare the per-instruction traces of two programs that accept the trace options.

Each program is run twice at most: first with --trace-hash, then, if the hash
files differ, with --trace-dump for the first differing 65536-instruction chunk.

With --trace-cycles both programs are asked for the extra time field, the hash
includes it and the report of the first difference compares the times. The
record format is documented in docs/notes/trace_format.md.
"""

import argparse
import contextlib
import io
import os
import shlex
import subprocess
import sys

CHUNK = 65536

BASE_FIELDS = ["index", "pc", "sr"] + [f"d{i}" for i in range(8)] + [f"a{i}" for i in range(8)]
CYCLE_FIELD = "cycles"


def fields_for(cycles):
    return BASE_FIELDS + ([CYCLE_FIELD] if cycles else [])


def run(prefix, extra):
    argv = shlex.split(prefix) + extra
    try:
        return subprocess.run(argv, capture_output=True, text=True)
    except OSError as exc:
        print(f"trace: cannot run {argv[0]}: {exc}", file=sys.stderr)
        sys.exit(2)


def fresh(path):
    try:
        os.remove(path)
    except FileNotFoundError:
        pass
    return path


def read_hashes(path):
    chunks = []
    end = None
    if not os.path.exists(path):
        return chunks, end
    with open(path) as f:
        for line in f:
            fields = line.split()
            if not fields:
                continue
            if fields[0] == "end":
                end = (int(fields[1]), fields[2])
            else:
                chunks.append((int(fields[0]), fields[1]))
    return chunks, end


def read_records(path, names):
    records = []
    if not os.path.exists(path):
        return records
    with open(path) as f:
        for line in f:
            fields = line.split()
            if len(fields) == len(names):
                records.append(fields)
    return records


def common_chunks(a, b):
    n = 0
    while n < len(a) and n < len(b) and a[n] == b[n]:
        n += 1
    return n


def stderr_tail(result):
    lines = result.stderr.splitlines()
    return lines[-5:]


def report_exit(label, result, end):
    if end is None:
        print(f"trace: {label} wrote no trace (exit {result.returncode})")
    else:
        print(f"trace: {label} ended after {end[0]} instructions (exit {result.returncode})")
    print(f"{label} stderr (last 5 lines):")
    tail = stderr_tail(result)
    if not tail:
        print("  <empty>")
    for line in tail:
        print(f"  {line}")


def mark_difference(a, b, names):
    left = [f"[{x}]" if x != y else x for x, y in zip(a, b)]
    right = [f"[{y}]" if x != y else y for x, y in zip(a, b)]
    differing = [name for name, x, y in zip(names, a, b) if x != y]
    return " ".join(left), " ".join(right), differing


def first_difference(recs_a, recs_b):
    n = min(len(recs_a), len(recs_b))
    i = 0
    while i < n and recs_a[i] == recs_b[i]:
        i += 1
    return i


def fail_first_difference(index, verdict, delta):
    if verdict == "time":
        print(f"FAIL: trace-compare first_diff={index} time_delta={delta:+d}")
    else:
        print(f"FAIL: trace-compare first_diff={index}")
    return 1


def report_record_difference(recs_a, recs_b, i, context, names, cycles):
    """Print the first differing record pair and return (verdict, time delta)."""
    print(f"trace: first difference at instruction {recs_a[i][0]}")
    for rec in recs_a[max(0, i - context):i]:
        print(f"  {' '.join(rec)}")
    left, right, differing = mark_difference(recs_a[i], recs_b[i], names)
    print(f"  a: {left}")
    print(f"  b: {right}")
    print(f"  differing fields: {' '.join(differing)}")
    if not cycles:
        return "instruction", None
    t1 = int(recs_a[i][-1])
    t2 = int(recs_b[i][-1])
    delta = t2 - t1
    if recs_a[i][:-1] == recs_b[i][:-1]:
        print(f"  same instruction, different time: rig {t1} game {t2}, "
              f"delta {delta:+d} master clocks (game - rig)")
        return "time", delta
    print(f"  different instruction: rig time {t1} game {t2}, "
          f"delta {delta:+d} master clocks (game - rig)")
    return "instruction", delta


def compare_records(recs_a, recs_b, context, names, cycles):
    i = first_difference(recs_a, recs_b)
    if i == len(recs_a) and i == len(recs_b):
        print(f"trace: identical instructions={i}")
        print("PASS: trace-compare")
        return 0
    if i == len(recs_a) or i == len(recs_b):
        last_common = recs_a[i - 1][0] if i else "none"
        print(f"trace: last common instruction {last_common}")
        print(f"FAIL: trace-compare last_common={last_common}")
        return 1
    verdict, delta = report_record_difference(recs_a, recs_b, i, context, names, cycles)
    return fail_first_difference(recs_a[i][0], verdict, delta)


def report_stops_earlier(prefix_a, a, hash_a, prefix_b, b, hash_b, work, context, names, cycles):
    end_a = hash_a[1][0] if hash_a[1] else None
    end_b = hash_b[1][0] if hash_b[1] else None
    report_exit("a", a, hash_a[1])
    report_exit("b", b, hash_b[1])

    known = [e for e in (end_a, end_b) if e is not None]
    limit = min(known) if known else 0
    last_common = None

    if limit > 0:
        start = (limit - 1) // CHUNK * CHUNK
        dump_a = fresh(os.path.join(work, "a.dump"))
        dump_b = fresh(os.path.join(work, "b.dump"))
        run(prefix_a, ["--trace-dump", dump_a, "--trace-from", str(start),
                       "--trace-count", str(CHUNK)])
        run(prefix_b, ["--trace-dump", dump_b, "--trace-from", str(start),
                       "--trace-count", str(CHUNK)])
        recs_a = read_records(dump_a, names)
        recs_b = read_records(dump_b, names)

        i = first_difference(recs_a, recs_b)
        if i > 0:
            last_common = recs_a[i - 1][0]
        if i < len(recs_a) and i < len(recs_b):
            verdict, delta = report_record_difference(recs_a, recs_b, i, context, names, cycles)
            return fail_first_difference(recs_a[i][0], verdict, delta)

    if last_common is None:
        print("trace: last common instruction none")
    else:
        print(f"trace: last common instruction {last_common}")
    print(f"FAIL: trace-compare last_common={last_common if last_common is not None else 'none'}")
    return 1


def synthetic(index, pc, cycles=None):
    record = [str(index), f"{pc:06X}", "2704"]
    record += ["00000000"] * 8
    record += ["00000000"] * 8
    if cycles is not None:
        record.append(str(cycles))
    return record


def run_records(recs_a, recs_b, cycles):
    names = fields_for(cycles)
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        code = compare_records(recs_a, recs_b, 0, names, cycles)
    return buf.getvalue(), code


def self_test():
    results = []

    def check(name, ok, detail=""):
        results.append(ok)
        if ok:
            print(f"self-test: {name} ok")
        else:
            print(f"self-test: {name} FAILED")
            for line in detail.splitlines():
                print(f"  {line}")

    base = [synthetic(0, 0x206), synthetic(1, 0x20C), synthetic(2, 0x212)]

    out, code = run_records(base, list(base), False)
    check("identical", code == 0 and "trace: identical instructions=3" in out, out)

    differing = list(base)
    differing[1] = synthetic(1, 0x210)
    out, code = run_records(base, differing, False)
    check("differing instruction",
          code == 1 and "first difference at instruction 1" in out
          and "differing fields: pc" in out and "same instruction" not in out, out)

    timed_a = [synthetic(0, 0x206, 0), synthetic(1, 0x20C, 700), synthetic(2, 0x212, 800)]
    timed_b = [synthetic(0, 0x206, 0), synthetic(1, 0x20C, 1008), synthetic(2, 0x212, 1108)]
    out, code = run_records(timed_a, timed_b, True)
    check("same instruction, different time",
          code == 1
          and "differing fields: cycles" in out
          and "same instruction, different time: rig 700 game 1008, delta +308 master clocks" in out
          and "FAIL: trace-compare first_diff=1 time_delta=+308" in out, out)

    timed_other = list(timed_a)
    timed_other[1] = synthetic(1, 0x210, 1008)
    out, code = run_records(timed_a, timed_other, True)
    check("different instruction with time",
          code == 1 and "different instruction: rig time 700 game 1008" in out
          and "same instruction" not in out, out)

    out, code = run_records(base, base[:2], False)
    check("one trace shorter",
          code == 1 and "trace: last common instruction 1" in out
          and "FAIL: trace-compare last_common=1" in out, out)

    out, code = run_records(timed_a, timed_a[:2], True)
    check("one trace shorter with time",
          code == 1 and "FAIL: trace-compare last_common=1" in out, out)

    if all(results):
        print(f"self-test: {len(results)} cases ok")
        return 0
    print(f"self-test: {results.count(False)} of {len(results)} cases failed")
    return 1


def option_rejected(result):
    return result.returncode != 0 and "unknown option --trace-cycles" in result.stderr


def main():
    parser = argparse.ArgumentParser(
        description="Compare two per-instruction traces (rig versus translated game).")
    parser.add_argument("--a", metavar="CMD_A",
                        help="command prefix for the first program (the rig)")
    parser.add_argument("--b", metavar="CMD_B",
                        help="command prefix for the second program (the game)")
    parser.add_argument("--work", metavar="DIR",
                        help="directory for the traces")
    parser.add_argument("--context", type=int, default=12, metavar="N",
                        help="records printed before the first difference (default 12)")
    parser.add_argument("--trace-cycles", action="store_true",
                        help="both programs were asked for the per-record time field")
    parser.add_argument("--self-test", action="store_true",
                        help="check the comparison itself on synthetic traces and exit")
    args = parser.parse_args()

    if args.self_test:
        return self_test()
    if not (args.a and args.b and args.work):
        parser.error("--a, --b and --work are required unless --self-test is given")

    names = fields_for(args.trace_cycles)

    os.makedirs(args.work, exist_ok=True)
    hash_a_path = fresh(os.path.join(args.work, "a.hash"))
    hash_b_path = fresh(os.path.join(args.work, "b.hash"))

    a = run(args.a, ["--trace-hash", hash_a_path])
    b = run(args.b, ["--trace-hash", hash_b_path])

    if args.trace_cycles:
        for label, result in (("rig", a), ("game", b)):
            if option_rejected(result):
                print(f"FAIL: trace-compare {label} does not accept --trace-cycles "
                      f"(exit {result.returncode}); the game trace binary needs the "
                      f"option, see docs/notes/trace_format.md")
                return 1

    hash_a = read_hashes(hash_a_path)
    hash_b = read_hashes(hash_b_path)

    if a.returncode == 0 and b.returncode == 0 and hash_a == hash_b and hash_a[1]:
        suffix = " (time included)" if args.trace_cycles else ""
        print(f"trace: identical instructions={hash_a[1][0]}{suffix}")
        print("PASS: trace-compare")
        return 0

    if hash_a == hash_b:
        return report_stops_earlier(args.a, a, hash_a, args.b, b, hash_b, args.work,
                                    args.context, names, args.trace_cycles)

    end_a = hash_a[1][0] if hash_a[1] else None
    end_b = hash_b[1][0] if hash_b[1] else None
    known = [e for e in (end_a, end_b) if e is not None]
    start = common_chunks(hash_a[0], hash_b[0]) * CHUNK

    if not known or min(known) <= start:
        return report_stops_earlier(args.a, a, hash_a, args.b, b, hash_b, args.work,
                                    args.context, names, args.trace_cycles)

    dump_a = fresh(os.path.join(args.work, "a.dump"))
    dump_b = fresh(os.path.join(args.work, "b.dump"))
    run(args.a, ["--trace-dump", dump_a, "--trace-from", str(start),
                 "--trace-count", str(CHUNK)])
    run(args.b, ["--trace-dump", dump_b, "--trace-from", str(start),
                 "--trace-count", str(CHUNK)])
    recs_a = read_records(dump_a, names)
    recs_b = read_records(dump_b, names)

    i = first_difference(recs_a, recs_b)

    if i == len(recs_a) or i == len(recs_b):
        return report_stops_earlier(args.a, a, hash_a, args.b, b, hash_b, args.work,
                                    args.context, names, args.trace_cycles)

    verdict, delta = report_record_difference(recs_a, recs_b, i, args.context, names,
                                              args.trace_cycles)
    return fail_first_difference(recs_a[i][0], verdict, delta)


if __name__ == "__main__":
    sys.exit(main())
