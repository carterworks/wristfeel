#!/usr/bin/env python3
"""Check every listed asset blob against the translated game decompressors.

The runner calls fn_004BBE (Enigma) or fn_0049CC (tile spans) from the
translated C in build/gen/gen_000.c, with the same register setup as the call
sites, and writes the destination buffer.  The check compares that buffer with
tools/assets/decompress.py byte for byte.
"""

import argparse
import os
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools", "assets"))

import list_assets

FUNCTIONS = {
    "enigma": 0x004BBE,
    "span": 0x0049CC,
}


def write_jobs(items, work_dir):
    os.makedirs(work_dir, exist_ok=True)
    jobs = []
    for index, item in enumerate(items):
        path = os.path.join(work_dir, "%s_%03d_%06X.bin"
                            % (item["format"], index, item["address"]))
        length = item["unpacked"] if item["format"] == "enigma" else 0
        dest = 0 if item["format"] == "enigma" else 0xFA00
        jobs.append((FUNCTIONS[item["format"]], item["address"], dest, length, path))
    job_path = os.path.join(work_dir, "jobs.txt")
    with open(job_path, "w", encoding="utf-8", newline="\n") as handle:
        for function, source, dest, length, path in jobs:
            handle.write("%X %X %X %d %s\n" % (function, source, dest, length, path))
    return job_path, [job[4] for job in jobs]


def main(argv):
    parser = argparse.ArgumentParser(description="verify the asset decoders")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--runner", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args(argv)

    try:
        with open(args.rom, "rb") as handle:
            rom = handle.read()
        items = list_assets.enumerate_assets(rom)
    except OSError as error:
        print("FAIL: check-assets cannot read ROM: %s" % error)
        return 1

    if not items:
        print("FAIL: check-assets no blobs listed")
        return 1

    if os.path.isdir(args.work):
        shutil.rmtree(args.work)
    job_path, outputs = write_jobs(items, args.work)

    run = subprocess.run(
        [args.runner, args.rom, job_path],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
    )
    if run.returncode != 0:
        print("FAIL: check-assets runner failed: %s" % run.stderr.strip())
        return 1

    formats = {}
    mismatches = []
    for item, path in zip(items, outputs):
        try:
            with open(path, "rb") as handle:
                produced = handle.read()
        except OSError as error:
            mismatches.append("%06X %s: %s" % (item["address"], item["format"], error))
            continue
        if produced != item["data"]:
            first = next(
                (index for index, pair in enumerate(zip(produced, item["data"]))
                 if pair[0] != pair[1]),
                min(len(produced), len(item["data"])),
            )
            mismatches.append(
                "%06X %s: first difference at %d"
                % (item["address"], item["format"], first)
            )
            continue
        entry = formats.setdefault(item["format"], {"checked": 0, "bytes": 0})
        entry["checked"] += 1
        entry["bytes"] += len(item["data"])

    if mismatches:
        for line in mismatches[:10]:
            print("mismatch: %s" % line)
        print("FAIL: check-assets %d of %d blobs differ"
              % (len(mismatches), len(items)))
        return 1

    for name in sorted(formats):
        print("format=%s blobs=%d bytes=%d"
              % (name, formats[name]["checked"], formats[name]["bytes"]))
    checked = sum(entry["checked"] for entry in formats.values())
    if checked < 5:
        print("FAIL: check-assets only %d blobs verified, need 5" % checked)
        return 1
    print("PASS: check-assets blobs=%d formats=%d" % (checked, len(formats)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
