#!/usr/bin/env python3
"""The gate must fail on each defect it exists to catch, on a scratch copy of
db/: a table bound without its reason, a speculative entry without its
provenance, a site without any record, an observed edge outside a reasoned
table, the three dishonest edits of review 0010 (a made-up const, a false
noise line, a long table cut to an `invalid@` that is a valid slot), one
false claim per record kind, and a ratchet that rises."""

import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TOOL = os.path.join(ROOT, "tools", "indirect_surface.py")
SIDECAR = "indirect_sites.txt"


def option(argv, name):
    for index, value in enumerate(argv):
        if value == name:
            return argv[index + 1]
    raise SystemExit("selftest: missing %s" % name)


def run_check(argv, db_dir):
    args = list(argv)
    args[args.index("--db") + 1] = db_dir
    result = subprocess.run(
        [sys.executable, TOOL, "check"] + args,
        cwd=ROOT, capture_output=True, text=True,
    )
    lines = (result.stdout + result.stderr).strip().splitlines()
    first_error = next((line for line in lines if line.startswith("error: ")), "")
    return result.returncode, lines[-1] if lines else "", first_error


def edit(db_dir, change):
    path = os.path.join(db_dir, SIDECAR)
    with open(path, "r", encoding="utf-8") as handle:
        lines = handle.read().splitlines()
    lines = change(lines)
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")


def first_index(lines, prefix):
    for index, line in enumerate(lines):
        if line.startswith(prefix):
            return index
    raise SystemExit("selftest: no line starting with %r" % prefix)


def strip_reason(lines):
    index = first_index(lines, "table ")
    fields = lines[index].split(" -- ")[0].split()
    lines[index] = " ".join(fields[:6])
    return lines


def strip_provenance(lines):
    index = first_index(lines, "spec ")
    fields = lines[index].split(" -- ")[0].split()
    lines[index] = " ".join(fields[:4])
    return lines


def drop_site(lines):
    site = lines[first_index(lines, "table ")].split()[1]
    return [line for line in lines if len(line.split()) < 2 or line.split()[1] != site]


def observed_outside_table(db_dir):
    with open(os.path.join(db_dir, SIDECAR), "r", encoding="utf-8") as handle:
        for line in handle:
            fields = line.split()
            if fields and fields[0] == "table" and fields[2] == "bra" and fields[6].startswith("invalid@"):
                site, base, stride, count = fields[1], int(fields[3], 16), int(fields[4]), int(fields[5])
                outside = base + (count + 4) * stride
                with open(os.path.join(db_dir, "indirect.txt"), "a", encoding="utf-8") as edges:
                    edges.write("j %s %06X\n" % (site, outside))
                return
    raise SystemExit("selftest: no branch table to extend")


def replace(prefix, new):
    def change(lines):
        index = first_index(lines, prefix)
        lines[index] = new
        return lines
    return lambda d: edit(d, change)


def append(new):
    return lambda d: edit(d, lambda lines: lines + [new])


def remove(prefix):
    def change(lines):
        index = first_index(lines, prefix)
        return lines[:index] + lines[index + 1:]
    return lambda d: edit(d, change)


def writers_minus_one(lines):
    index = first_index(lines, "table 017924 ")
    fields = lines[index].split(" -- ")[0].split()
    cited = fields[6].split("@")[1].split(",")
    fields[6] = "writers@" + ",".join(cited[1:])
    lines[index] = " ".join(fields)
    return lines


CASES = [
    ("made-up const (review 0010)", replace("open 0127FC ", "const 0127FC 012800 writer@0127FC")),
    ("false noise line (review 0010)", append("noise 02C276 02C282 -- interrupt artefact")),
    ("long table cut to invalid@ (review 0010)", replace("table 054E66 long 055F26 4 51 ", "table 054E66 long 055F26 4 50 invalid@055FEE")),
    ("table: ctl@ on a branch slot", replace("table 01160E ", "table 01160E bra 011612 4 9 ctl@011632")),
    ("table: writers@ missing a writer", lambda d: edit(d, writers_minus_one)),
    ("list: terminator moved", replace("list 00BAA2 ", "list 00BAA2 00BADA 8 4 term@00BAFA via@00BA88")),
    ("walk: interpreter without a table", replace("walk 0559DC ", "walk 0559DC call interp@0557B2 M:056364:18")),
    ("range: decoding misses the end", replace("range 006C8E 004C3E ", "range 006C8E 004C3E 004CA7 irq@0042F0")),
    ("field: closed on an object field", replace("field 019908 ", "field 019908 closed obj:+18")),
    ("field: closed with an unlisted writer", remove("const 0042CE 00D1C0 ")),
    ("const: record long is another target", replace("const 019908 01FBBA ", "const 019908 01FBBA writer@0198B8+1C")),
]


def main(argv):
    db = option(argv, "--db")
    stored = option(argv, "--stored")
    if not os.path.exists(stored):
        print("FAIL: indirect-surface-selftest no stored surface")
        return 1
    cases = [
        ("table without a reason", lambda d: edit(d, strip_reason)),
        ("speculative entry without provenance", lambda d: edit(d, strip_provenance)),
        ("site without a record", lambda d: edit(d, drop_site)),
        ("observed edge outside its table", observed_outside_table),
    ] + CASES + [("ratchet: structural above stored", "ratchet")]
    failures = []
    for name, mutate in cases:
        scratch = tempfile.mkdtemp(prefix="indirect-selftest-")
        try:
            copy = os.path.join(scratch, "db")
            shutil.copytree(db, copy)
            args = list(argv)
            if mutate == "ratchet":
                lowered = os.path.join(scratch, "surface.txt")
                with open(stored, "r", encoding="utf-8") as source, open(lowered, "w", encoding="utf-8") as target:
                    for line in source:
                        fields = line.split()
                        if len(fields) == 2 and fields[0] == "structural":
                            line = "structural %d\n" % (int(fields[1]) - 1)
                        target.write(line)
                args[args.index("--stored") + 1] = lowered
            else:
                mutate(copy)
            code, last, first_error = run_check(args, copy)
        finally:
            shutil.rmtree(scratch, ignore_errors=True)
        if code == 0 or not last.startswith("FAIL:"):
            failures.append(name)
        print("selftest %-42s -> rc=%d %s" % (name, code, last))
        if first_error:
            print("    " + first_error[:200])
    if failures:
        print("FAIL: indirect-surface-selftest the gate accepted: " + ", ".join(failures))
        return 1
    print("PASS: indirect-surface-selftest cases=%d" % len(cases))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
