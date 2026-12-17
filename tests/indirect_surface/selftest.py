#!/usr/bin/env python3
"""The gate must fail on each defect it exists to catch, on a scratch copy of
db/: a table bound without its reason, a speculative entry without its
provenance, a site without any record, an observed edge outside a reasoned
table, the three dishonest edits of review 0010 (a made-up const, a false
noise line, a long table cut to an `invalid@` that is a valid slot), one
false claim per record kind, a ratchet that rises, and dead code between the
targets of a site with no reason that bounds its table (a gap: the shape of the
004982 -> 0049B2 trap).  The gap cases name the site and the missing member in
the expected error; the sparse offset table 0576C2 must pass with its reason
and fail without it.  Review 0015 adds: a free-text sibling line beside the
pre-fix 045F1E (m6), each false beyond/domain/peer claim, a beyond record
removed, an inline@ slot that is code only because the record says so (S6),
and every ratchet key moved the wrong way by one."""

import concurrent.futures
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TOOL = os.path.join(ROOT, "tools", "indirect_surface.py")
SIDECAR = "indirect_sites.txt"
sys.path.insert(0, os.path.join(ROOT, "tools"))
from run_jobs import Slots  # noqa: E402


def option(argv, name):
    for index, value in enumerate(argv):
        if value == name:
            return argv[index + 1]
    raise SystemExit("selftest: missing %s" % name)


def run_check(argv, db_dir):
    """(rc, last line, first error, every error line)."""
    args = list(argv)
    args[args.index("--db") + 1] = db_dir
    result = subprocess.run(
        [sys.executable, TOOL, "check"] + args,
        cwd=ROOT, capture_output=True, text=True,
    )
    lines = (result.stdout + result.stderr).strip().splitlines()
    errors = [line for line in lines if line.startswith("error: ")]
    return result.returncode, lines[-1] if lines else "", errors[0] if errors else "", errors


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


def edit_edges(db_dir, change):
    path = os.path.join(db_dir, "indirect.txt")
    with open(path, "r", encoding="utf-8") as handle:
        lines = handle.read().splitlines()
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(change(lines)) + "\n")


def without_site_records(site, replacement):
    def change(lines):
        kept = [line for line in lines if len(line.split()) < 2 or line.split()[1] != site]
        return kept + [replacement]
    return change


def drop_edge(edge):
    return lambda lines: [line for line in lines if line.strip() != edge]


def add_edge(edge):
    return lambda lines: lines + [edge]


def gap_interior_member_removed(db_dir):
    edit(db_dir, lambda lines: [line for line in lines if not line.startswith("const 004982 0049B2 ")])
    edit_edges(db_dir, drop_edge("j 004982 0049B2"))


def gap_prefix_004982(db_dir):
    edit(db_dir, without_site_records("004982", "open 004982 computed-transfer"))
    edit_edges(db_dir, drop_edge("j 004982 0049B2"))


def gap_slot_table_member_removed(db_dir):
    edit(db_dir, without_site_records("0127FC", "open 0127FC computed-transfer"))
    edit_edges(db_dir, drop_edge("j 0127FC 012808"))


def gap_sparse_without_reason(db_dir):
    edit(db_dir, without_site_records("0576C2", "open 0576C2 computed-transfer"))
    edit_edges(db_dir, add_edge("j 0576C2 0576CE"))


def pre_fix_045F1E_with_sibling(db_dir):
    replace("table 045F1E ", "table 045F1E bra 045F22 4 9 invalid@045F46 -- moved")(db_dir)
    append("sibling 045F1E 01160E -- made up: 01160E reads the same word")(db_dir)


def writers_minus_one(lines):
    index = first_index(lines, "table 017924 ")
    fields = lines[index].split(" -- ")[0].split()
    cited = fields[6].split("@")[1].split(",")
    fields[6] = "writers@" + ",".join(cited[1:])
    lines[index] = " ".join(fields)
    return lines


CASES = [
    ("made-up const (review 0010)", replace("open 05752A ", "const 05752A 057532 writer@05752A")),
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

GAP_CASES = [
    ("gap: interior member of 004982 removed", gap_interior_member_removed, "a3 can hold 0049B2, which no const line lists"),
    ("gap: 004982 as before the trap fix", gap_prefix_004982, "site 004982 gap: 0049B2 "),
    ("gap: slot of 0127FC removed", gap_slot_table_member_removed, "site 0127FC gap: 012808 "),
    ("gap: sparse 0576C2 without its reason", gap_sparse_without_reason, "site 0576C2 gap: 0576F6 "),
    ("reg field: a value without its const", remove("const 019908 01FBBA "), "a5 can hold 01FBBA, which no const line lists"),
    ("reg field: a const the register cannot hold", append("const 01FE4C 01FBBA writer@0174B0"), "const 01FBBA is not a value a5 can hold"),
    ("table bases: one base of 0127FC missing", remove("table 0127FC bra 012818 "), "a0 can hold base 012818"),
    ("bytes@: index range too short", replace("table 038894 bra 038898 ", "table 038894 bra 038898 4 2 bytes@0388B0,1,10,1 via@038886 -- moved"), "outside bytes@0388B0+10"),
    ("long via: base moved", replace("table 02DE64 ", "table 02DE64 long 02DE8E 8 3 next@02DEA6 via@02DE62 -- moved"), "not 02DE8E"),
    ("sibling: 045F1E as before its fix", replace("table 045F1E ", "table 045F1E bra 045F22 4 9 invalid@045F46 -- moved"), "site 045F1E sibling: "),
    ("m6: pre-fix 045F1E with a made-up sibling line", pre_fix_045F1E_with_sibling, "a sibling line does not excuse the values past the table"),
    ("sibling: a line where none is needed", append("sibling 00B73E 00AC1C -- made up"), "not needed"),
    ("sibling: reason names another index", append("sibling 00B73E 01160E -- moved"), "the two tables do not read the same RAM index"),
    ("sibling: reason names a smaller table", append("sibling 00A3FC 00A69A -- moved"), "00A69A does not allow a larger index"),
    ("sibling@: one slot too many", replace("table 0364E4 ", "table 0364E4 bra 0364E8 4 16 sibling@0366CE -- moved"), "site 0366CE sibling: its table allows index E of the word at FFE65E, site 0364E4 allows F"),
    ("S6: inline@ on a slot that is data", replace("table 02A1D0 ", "table 02A1D0 bra 02A1D4 4 5 inline@02A1E4 -- moved"), "02A1E4 is code only because a record says so"),
    ("beyond: a record removed", remove("beyond 045F1E 320 "), "site 045F1E: value 320 past the table is code"),
    ("beyond: wrong target", replace("beyond 01160E 3C0 ", "beyond 01160E 3C0 0119D6 writer@03A81C -- moved"), "the original goes to 0119D2"),
    ("beyond: crash on a code value", replace("beyond 01160E 3C0 ", "beyond 01160E 3C0 crash writer@03A81C -- moved"), "crash, but code"),
    ("beyond: code on a crash value", replace("beyond 01186A B0B ", "beyond 01186A B0B 012379 writer@025C1C -- moved"), "the original goes to 012379, crash"),
    ("N1: crash claimed where the original rejoins (00B756)", append("beyond 00B73E 5 crash sibling@00AC1C,00B45E -- made up: inside an analysed instruction"), "crash, but undecided"),
    ("N1: crash claimed on FFE63C (01160E $600 -> 011C12)", append("beyond 01160E 600 crash writer@032B7A,03337C -- made up: inside an analysed instruction"), "crash, but undecided"),
    ("N1: code claimed on an alternate decoding", append("beyond 045F1E 3C0 0462E2 writer@03A81C -- made up"), "the original goes to 0462E2, undecided"),
    ("N1: a crash record removed", remove("beyond 01186A B0B "), "site 01186A: value B0B past the table is crash"),
    ("N1: the last crash record of a crash site removed", remove("beyond 0562AE 12 "), "site 0562AE: value 12 past the table is crash"),
    ("N1: crash on a fault only after a branch (013550 $404)", append("beyond 013550 404 crash writer@013318 -- made up: dblt to an odd address"), "crash, but undecided"),
    ("beyond: writer that stores another value", replace("beyond 01160E 3C0 ", "beyond 01160E 3C0 0119D2 writer@0358EA -- moved"), "writer@0358EA does not produce the value"),
    ("one-past-end: a spec removed", remove("spec 0075D6 0075FA one-past-end "), "site 0075D6: index COUNT runs the code at 0075FA"),
    ("one-past-end: a spec moved one slot on", replace("spec 0075D6 0075FA one-past-end ", "spec 0075D6 0075FE one-past-end from@0075DA -- moved"), "spec 0075D6 0075FE one-past-end: not the analysed instruction"),
    ("domain: shrunk below a constant writer", replace("domain FFE57D ", "domain FFE57D 0-10 -- moved"), "outside the domain"),
    ("peer@: one slot too many", replace("table 012BF6 ", "table 012BF6 bra 012BFA 4 7 peer@012C6E -- moved"), "the table has 7 slots"),
]
RATCHET_CASES = [
    ("surface", -1), ("not_proven", -1), ("sibling_excused", -1),
    ("exceeding_writer", -1), ("crash_excused", -1), ("hand_reviewed", -1), ("proven", 1),
]
PASS_CASES = [
    ("no gap: sparse 0576C2 with its table reason", lambda d: None, "site 0576C2 gap"),
]


RECORD_CASES = [
    ("table without a reason", lambda d: edit(d, strip_reason)),
    ("speculative entry without provenance", lambda d: edit(d, strip_provenance)),
    ("site without a record", lambda d: edit(d, drop_site)),
    ("observed edge outside its table", observed_outside_table),
] + CASES
RATCHET_CASES_ALL = [
    ("ratchet: %s moved by %d in the stored file" % (key, delta), ("ratchet", key, delta),
     "check-indirect-surface %s=" % key, "FAIL") for key, delta in RATCHET_CASES
]
PARTS = ("low", "mid", "high", "top")


def cases_for(part):
    records = [(name, mutate, None, "FAIL") for name, mutate in RECORD_CASES]
    ratchet = list(RATCHET_CASES_ALL)
    gaps = [(name, mutate, expect, "FAIL") for name, mutate, expect in GAP_CASES]
    passed = [(name, mutate, absent, "PASS") for name, mutate, absent in PASS_CASES]
    if part is None:
        return records + ratchet + gaps + passed
    if part == "low":
        return records
    if part == "mid":
        return ratchet + passed
    if part == "high":
        return gaps[:16]
    if part == "top":
        return gaps[16:]
    raise SystemExit("selftest: unknown part %r" % part)


def main(argv):
    argv = list(argv)
    part = None
    list_cases = False
    rest = []
    index = 0
    while index < len(argv):
        if argv[index] == "--part" and index + 1 < len(argv):
            part = argv[index + 1]
            index += 2
        elif argv[index] == "--list-cases":
            list_cases = True
            index += 1
        else:
            rest.append(argv[index])
            index += 1
    if part is not None and part not in PARTS:
        print("FAIL: indirect-surface-selftest unknown part %s" % part)
        return 1
    if list_cases:
        for case in cases_for(part):
            print(case[0])
        return 0
    argv = rest
    db = option(argv, "--db")
    stored = option(argv, "--stored")
    if not os.path.exists(stored):
        print("FAIL: indirect-surface-selftest no stored surface")
        return 1
    cases = cases_for(part)
    slots = Slots()

    def run_case(case):
        name, mutate, expect, outcome = case
        with slots.hold(250, label="indirect-selftest"):
            scratch = tempfile.mkdtemp(prefix="indirect-selftest-")
            try:
                copy = os.path.join(scratch, "db")
                shutil.copytree(db, copy)
                args = list(argv)
                if isinstance(mutate, tuple):
                    _, key, delta = mutate
                    lowered = os.path.join(scratch, "surface.txt")
                    with open(stored, "r", encoding="utf-8") as source, open(lowered, "w", encoding="utf-8") as target:
                        for line in source:
                            fields = line.split()
                            if len(fields) == 2 and fields[0] == key:
                                line = "%s %d\n" % (key, int(fields[1]) + delta)
                            target.write(line)
                    args[args.index("--stored") + 1] = lowered
                else:
                    mutate(copy)
                code, last, first_error, errors = run_check(args, copy)
                errors = errors + [last]
            finally:
                shutil.rmtree(scratch, ignore_errors=True)
        failure = None
        if outcome == "PASS":
            if code != 0 or not last.startswith("PASS:") or any(expect in error for error in errors):
                failure = name
        elif code == 0 or not last.startswith("FAIL:"):
            failure = name
        elif expect is not None and not any(expect in error for error in errors):
            failure = name + " (no error naming %r)" % expect.strip()
        if expect is not None and outcome == "FAIL":
            first_error = next((error for error in errors if expect in error), first_error)
        lines = ["selftest %-42s -> rc=%d %s" % (name, code, last)]
        if first_error:
            lines.append("    " + first_error[:200])
        return failure, lines

    failures = []
    with concurrent.futures.ThreadPoolExecutor(slots.parallel) as pool:
        for failure, lines in pool.map(run_case, cases):
            if failure:
                failures.append(failure)
            print("\n".join(lines), flush=True)
    if failures:
        print("FAIL: indirect-surface-selftest wrong outcome: " + ", ".join(failures))
        return 1
    if part is None:
        print("PASS: indirect-surface-selftest cases=%d" % len(cases))
    else:
        print("PASS: indirect-surface-selftest part=%s cases=%d" % (part, len(cases)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
