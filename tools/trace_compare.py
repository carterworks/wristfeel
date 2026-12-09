#!/usr/bin/env python3
"""Compare the per-instruction traces of two programs that accept the trace options.

Each program is run twice at most: first with --trace-hash, then, if the hash
files differ, with --trace-dump for the first differing 65536-instruction chunk.
"""

import argparse
import os
import shlex
import subprocess
import sys

CHUNK = 65536

FIELDS = ["index", "pc", "sr"] + [f"d{i}" for i in range(8)] + [f"a{i}" for i in range(8)]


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


def read_records(path):
    records = []
    if not os.path.exists(path):
        return records
    with open(path) as f:
        for line in f:
            fields = line.split()
            if len(fields) == len(FIELDS):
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


def mark_difference(a, b):
    left = [f"[{x}]" if x != y else x for x, y in zip(a, b)]
    right = [f"[{y}]" if x != y else y for x, y in zip(a, b)]
    differing = [name for name, x, y in zip(FIELDS, a, b) if x != y]
    return " ".join(left), " ".join(right), differing


def report_stops_earlier(prefix_a, a, hash_a, prefix_b, b, hash_b, work, context):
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
        recs_a = read_records(dump_a)
        recs_b = read_records(dump_b)

        i = 0
        while i < len(recs_a) and i < len(recs_b) and recs_a[i] == recs_b[i]:
            i += 1
        if i > 0:
            last_common = recs_a[i - 1][0]
        if i < len(recs_a) and i < len(recs_b):
            left, right, differing = mark_difference(recs_a[i], recs_b[i])
            print(f"trace: first difference at instruction {recs_a[i][0]}")
            for rec in recs_a[max(0, i - context):i]:
                print(f"  {' '.join(rec)}")
            print(f"  a: {left}")
            print(f"  b: {right}")
            print(f"  differing fields: {' '.join(differing)}")
            print(f"FAIL: trace-compare first_diff={recs_a[i][0]}")
            return 1

    if last_common is None:
        print("trace: last common instruction none")
    else:
        print(f"trace: last common instruction {last_common}")
    print(f"FAIL: trace-compare last_common={last_common if last_common is not None else 'none'}")
    return 1


args = None


def main():
    global args
    parser = argparse.ArgumentParser(
        description="Compare two per-instruction traces (rig versus translated game).")
    parser.add_argument("--a", required=True, metavar="CMD_A",
                        help="command prefix for the first program")
    parser.add_argument("--b", required=True, metavar="CMD_B",
                        help="command prefix for the second program")
    parser.add_argument("--work", required=True, metavar="DIR",
                        help="directory for the traces")
    parser.add_argument("--context", type=int, default=12, metavar="N",
                        help="records printed before the first difference (default 12)")
    args = parser.parse_args()

    os.makedirs(args.work, exist_ok=True)
    hash_a_path = fresh(os.path.join(args.work, "a.hash"))
    hash_b_path = fresh(os.path.join(args.work, "b.hash"))

    a = run(args.a, ["--trace-hash", hash_a_path])
    b = run(args.b, ["--trace-hash", hash_b_path])

    hash_a = read_hashes(hash_a_path)
    hash_b = read_hashes(hash_b_path)

    if a.returncode == 0 and b.returncode == 0 and hash_a == hash_b and hash_a[1]:
        print(f"trace: identical instructions={hash_a[1][0]}")
        print("PASS: trace-compare")
        return 0

    if hash_a == hash_b:
        return report_stops_earlier(args.a, a, hash_a, args.b, b, hash_b, args.work, args.context)

    end_a = hash_a[1][0] if hash_a[1] else None
    end_b = hash_b[1][0] if hash_b[1] else None
    known = [e for e in (end_a, end_b) if e is not None]
    start = common_chunks(hash_a[0], hash_b[0]) * CHUNK

    if not known or min(known) <= start:
        return report_stops_earlier(args.a, a, hash_a, args.b, b, hash_b, args.work, args.context)

    dump_a = fresh(os.path.join(args.work, "a.dump"))
    dump_b = fresh(os.path.join(args.work, "b.dump"))
    run(args.a, ["--trace-dump", dump_a, "--trace-from", str(start),
                 "--trace-count", str(CHUNK)])
    run(args.b, ["--trace-dump", dump_b, "--trace-from", str(start),
                 "--trace-count", str(CHUNK)])
    recs_a = read_records(dump_a)
    recs_b = read_records(dump_b)

    i = 0
    while i < len(recs_a) and i < len(recs_b) and recs_a[i] == recs_b[i]:
        i += 1

    if i == len(recs_a) or i == len(recs_b):
        return report_stops_earlier(args.a, a, hash_a, args.b, b, hash_b, args.work, args.context)

    print(f"trace: first difference at instruction {recs_a[i][0]}")
    for rec in recs_a[max(0, i - args.context):i]:
        print(f"  {' '.join(rec)}")
    left, right, differing = mark_difference(recs_a[i], recs_b[i])
    print(f"  a: {left}")
    print(f"  b: {right}")
    print(f"  differing fields: {' '.join(differing)}")
    print(f"FAIL: trace-compare first_diff={recs_a[i][0]}")
    return 1


if __name__ == "__main__":
    sys.exit(main())
