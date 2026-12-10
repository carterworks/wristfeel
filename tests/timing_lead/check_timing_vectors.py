"""check-timing-vectors: the 68000 time rules of docs/hw/timing_spec_2.md, measured.

Runs the timing vectors (oracle/timing/vectors.h) on the reference and on the
rig's core with the rig's rules, and compares
  - the reference's output with tests/timing_lead/expected_vectors.txt (the
    measured vectors the specification quotes),
  - the rig's time and refresh deadline with the reference's, vector by vector,
  - the rig core's per-opcode base table with the reference's, where the only
    allowed differences are the families whose data-dependent part each side
    adds at run time from a different base (MULU/MULS, CHK, TRAP and TRAPV,
    which the reference charges wholly at run time), proven equal by the vectors.
Result and flag differences (not time) are printed as notes: they belong to
the instruction difftest, not to this check.
"""

import argparse
import os
import re
import subprocess
import sys

LINE = re.compile(r"^(\S+)\s+delta=(\d+) cpu=\d+ deadline=([+-]\d+) d0=([0-9A-F]+) sr=([0-9A-F]+) pc=([0-9A-F]+)$")
EXPECT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "expected_vectors.txt")


def run(cmd):
    out = subprocess.run(cmd, check=True, capture_output=True, text=True).stdout
    rows = []
    for line in out.splitlines():
        m = LINE.match(line)
        if not m:
            sys.exit(f"FAIL: check-timing-vectors unparsable line from {cmd[0]}: {line!r}")
        rows.append(m.groups())
    return out, rows


def table_differences(ref_table, rig_table):
    ref = open(ref_table, "rb").read()
    rig = open(rig_table, "rb").read()
    bad = []
    for op in range(0x10000):
        if rig[op] == 0 or ref[op] == rig[op]:
            continue
        multiply = (op & 0xF0C0) == 0xC0C0 and (op & 0x0038) != 0x0008
        check = (op & 0xF1C0) == 0x4180
        trap = (op & 0xFFF0) == 0x4E40 or op == 0x4E76
        if multiply and rig[op] == ref[op] + 38:
            continue
        if check and rig[op] == ref[op] + 10:
            continue
        if trap and ref[op] == 0:
            continue
        bad.append(f"{op:04X} ref={ref[op]} rig={rig[op]}")
    return bad


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ref", required=True)
    ap.add_argument("--rig", required=True)
    ap.add_argument("--ref-table", required=True)
    ap.add_argument("--rig-table", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--write-expect", action="store_true")
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)

    ref_text, ref = run([a.ref, os.path.join(a.work, "vectors_rom.bin")])
    rig_text, rig = run([a.rig])
    with open(os.path.join(a.work, "ref.txt"), "w") as f:
        f.write(ref_text)
    with open(os.path.join(a.work, "rig.txt"), "w") as f:
        f.write(rig_text)
    if a.write_expect:
        with open(EXPECT, "w") as f:
            f.write(ref_text)

    failures = []
    expected = open(EXPECT).read().splitlines()
    measured = ref_text.splitlines()
    if expected != measured:
        first = next((i for i, (x, y) in enumerate(zip(expected, measured)) if x != y),
                     min(len(expected), len(measured)))
        failures.append(f"reference differs from {os.path.basename(EXPECT)} at line {first + 1}")
        print(f"reference line {first + 1}: expected {expected[first] if first < len(expected) else 'EOF'!r}")
        print(f"reference line {first + 1}: measured {measured[first] if first < len(measured) else 'EOF'!r}")

    if len(ref) != len(rig):
        failures.append(f"vector counts differ ref={len(ref)} rig={len(rig)}")
    time_diffs = 0
    notes = 0
    for r, g in zip(ref, rig):
        name, delta, deadline, d0, sr, pc = r
        if g[0] != name:
            failures.append(f"vector order differs at {name}")
            break
        if (delta, deadline, pc) != (g[1], g[2], g[5]):
            time_diffs += 1
            print(f"time {name}: reference delta={delta} deadline={deadline} pc={pc}; "
                  f"rig delta={g[1]} deadline={g[2]} pc={g[5]}")
        elif (d0, sr) != (g[3], g[4]):
            notes += 1
            if notes <= 5:
                print(f"note {name}: results differ (not time): reference d0={d0} sr={sr}; "
                      f"rig d0={g[3]} sr={g[4]}")
    if time_diffs:
        failures.append(f"time_differences={time_diffs}")

    bad = table_differences(a.ref_table, a.rig_table)
    for line in bad[:10]:
        print(f"table {line}")
    if bad:
        failures.append(f"table_differences={len(bad)}")

    summary = f"vectors={len(ref)} time_differences={time_diffs} table_differences={len(bad)} result_notes={notes}"
    print(summary)
    if failures:
        print(f"FAIL: check-timing-vectors {'; '.join(failures)}")
        sys.exit(1)
    print(f"PASS: check-timing-vectors {summary}")


if __name__ == "__main__":
    main()
