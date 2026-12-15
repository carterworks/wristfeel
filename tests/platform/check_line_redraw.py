#!/usr/bin/env python3
"""Compare the platform VDP's line-redraw rows with the reference's at test time."""

import os
import re
import subprocess
import sys
from pathlib import Path

HEADER = Path(__file__).resolve().parent / "line_redraw_cases.h"
VDP_HEADER = Path(__file__).resolve().parent.parent.parent / "src" / "platform" / "vdp.h"
PIXEL_CHARS = 6
COLUMNS = 320
STATES = ("before", "after")


def fail(reason):
    print(f"FAIL: check-line-redraw {reason}")
    sys.exit(1)


def expected_cases():
    try:
        text = HEADER.read_text(encoding="utf-8")
    except OSError as exc:
        fail(f"cases_header={HEADER.name} error={type(exc).__name__}")
    match = re.search(r"static const struct lr_case lr_cases\[\] = \{(.*?)\n\};", text, re.S)
    if not match:
        fail(f"cases_header={HEADER.name} table_missing")
    names = re.findall(r'^\s*\{\s*"([^"]+)"', match.group(1), re.M)
    if not names:
        fail(f"cases_header={HEADER.name} no_cases")
    if len(names) != len(set(names)):
        fail(f"cases_header={HEADER.name} duplicate_case")
    return names



def expected_beyond_active_cases():
    try:
        text = HEADER.read_text(encoding="utf-8")
    except OSError as exc:
        fail(f"cases_header={HEADER.name} error={type(exc).__name__}")
    match = re.search(r"static const struct lr_case lr_cases\[\] = \{(.*?)\n\};", text, re.S)
    if not match:
        fail(f"cases_header={HEADER.name} table_missing")
    defines = {
        name: int(value)
        for name, value in re.findall(r"^#define\s+(\w+)\s+(-?\d+)\s*$", text, re.M)
    }
    rows = {}
    for entry in re.finditer(r'^\s*\{\s*"([^"]+)",\s*\d+,\s*([^,]+),', match.group(1), re.M):
        token = entry.group(2).strip()
        if re.fullmatch(r"-?\d+", token):
            rows[entry.group(1)] = int(token)
        elif token in defines:
            rows[entry.group(1)] = defines[token]
        else:
            fail(f"cases_header={HEADER.name} row_unknown={token}")
    beyond = [case for case in expected_cases() if rows.get(case, -1) >= 224]
    if not beyond:
        fail("no_case_beyond_active_lines")
    return beyond


def expected_fb_height():
    try:
        text = VDP_HEADER.read_text(encoding="utf-8")
    except OSError as exc:
        fail(f"vdp_header={VDP_HEADER.name} error={type(exc).__name__}")
    match = re.search(r"^#define\s+VDP_FB_H\s+(\d+)\s*$", text, re.M)
    if not match:
        fail(f"vdp_header={VDP_HEADER.name} fb_height_missing")
    return int(match.group(1))


def expected_pairs():
    try:
        text = HEADER.read_text(encoding="utf-8")
    except OSError as exc:
        fail(f"cases_header={HEADER.name} error={type(exc).__name__}")
    match = re.search(r"static const struct lr_pair lr_pairs\[\] = \{(.*?)\n\};", text, re.S)
    if not match:
        fail(f"cases_header={HEADER.name} pairs_missing")
    pairs = re.findall(r'^\s*\{\s*"([^"]+)",\s*"([^"]+)"\s*\}', match.group(1), re.M)
    if not pairs:
        fail(f"cases_header={HEADER.name} no_pairs")
    return pairs

def parse_output(label, binary):
    try:
        proc = subprocess.run([binary], capture_output=True, text=True, timeout=60)
    except OSError as exc:
        fail(f"driver={label} path={binary} missing_or_unrunnable error={type(exc).__name__}")
    except subprocess.TimeoutExpired:
        fail(f"driver={label} path={binary} timeout")
    if proc.returncode != 0:
        for line in proc.stdout.splitlines():
            if line.startswith("FAIL:"):
                print(line)
                sys.exit(1)
        fail(f"driver={label} path={binary} exit={proc.returncode}")
    assertions = {}
    for line in proc.stderr.splitlines():
        if not line.startswith("fb_assertion=passed "):
            continue
        fields = dict(token.partition("=")[::2] for token in line.split()[1:])
        case = fields.get("case")
        rows_text = fields.get("rows")
        if not case or not rows_text or not rows_text.isdigit():
            fail(f"driver={label} malformed_assertion")
        assertions[case] = int(rows_text)
    rows = {}
    order = []
    for number, line in enumerate(proc.stdout.splitlines(), 1):
        tokens = line.split()
        if len(tokens) != 5:
            fail(f"driver={label} malformed_line={number}")
        fields = {}
        for token in tokens:
            key, sep, value = token.partition("=")
            if not sep or key in fields or not value:
                fail(f"driver={label} malformed_line={number}")
            fields[key] = value
        if set(fields) != {"case", "frame", "row", "state", "pixels"}:
            fail(f"driver={label} malformed_line={number}")
        case = fields["case"]
        state = fields["state"]
        try:
            int(fields["frame"])
            int(fields["row"])
        except ValueError:
            fail(f"driver={label} malformed_line={number}")
        if state not in STATES:
            fail(f"driver={label} malformed_line={number}")
        pixels = fields["pixels"]
        if len(pixels) != COLUMNS * PIXEL_CHARS:
            fail(f"driver={label} malformed_line={number}")
        try:
            int(pixels, 16)
        except ValueError:
            fail(f"driver={label} malformed_line={number}")
        key = (case, state)
        if key in rows:
            fail(f"driver={label} case={case} state={state} duplicate_row")
        if case not in order:
            order.append(case)
        rows[key] = fields
    if not rows:
        fail(f"driver={label} no_case_rows")
    return rows, order, assertions


def diff_pixels(a, b):
    return sum(1 for i in range(0, len(a), PIXEL_CHARS) if a[i:i + PIXEL_CHARS] != b[i:i + PIXEL_CHARS])


def check_cases(label, rows, order, expected):
    if len(order) != len(expected):
        fail(f"driver={label} cases={len(order)} expected={len(expected)}")
    if set(order) != set(expected):
        fail(f"driver={label} case_set_mismatch")
    if len(rows) != len(expected) * len(STATES):
        fail(f"driver={label} rows={len(rows)} expected={len(expected) * len(STATES)}")
    for case in expected:
        for state in STATES:
            if (case, state) not in rows:
                fail(f"driver={label} case={case} state={state} missing_row")


def main():
    if len(sys.argv) != 3:
        fail("usage reference-driver game-driver")
    expected = expected_cases()
    beyond = expected_beyond_active_cases()
    fb_height = expected_fb_height()
    ref_rows, ref_order, ref_assertions = parse_output("reference", sys.argv[1])
    game_rows, game_order, game_assertions = parse_output("game", sys.argv[2])
    check_cases("reference", ref_rows, ref_order, expected)
    check_cases("game", game_rows, game_order, expected)
    for case in beyond:
        if case not in game_assertions:
            fail(f"case={case} fb_assertion_missing")
        if game_assertions[case] != fb_height:
            fail(f"case={case} fb_assertion_rows={game_assertions[case]} expected={fb_height}")
    pairs = expected_pairs()
    for left, right in pairs:
        if left not in expected or right not in expected:
            fail(f"pair={left},{right} unknown_case")
        left_pixels = ref_rows[(left, "after")]["pixels"]
        right_pixels = ref_rows[(right, "after")]["pixels"]
        if left_pixels == right_pixels:
            fail(f"pair={left},{right} reference_rows_equal")
        print(f"pair={left},{right} reference=differs pixels={diff_pixels(left_pixels, right_pixels)}")
    if os.environ.get("LINE_REDRAW_VERBOSE"):
        for case in expected:
            ref_before = ref_rows[(case, "before")]
            ref_after = ref_rows[(case, "after")]
            game_before = game_rows[(case, "before")]
            game_after = game_rows[(case, "after")]
            before_diff = diff_pixels(ref_before["pixels"], game_before["pixels"])
            after_diff = diff_pixels(ref_after["pixels"], game_after["pixels"])
            assertion = (
                f"fb_assertion=holds rows={game_assertions[case]}"
                if case in game_assertions
                else "fb_assertion=none"
            )
            print(
                f"case={case} frame={ref_after['frame']} row={ref_after['row']} "
                f"before={'matches' if before_diff == 0 else 'differs'} "
                f"after={'matches' if after_diff == 0 else 'differs'} "
                f"before_pixels={before_diff} after_pixels={after_diff} {assertion}"
            )
    mismatches = []
    for case in expected:
        for state in STATES:
            key = (case, state)
            ref = ref_rows[key]
            game = game_rows[key]
            if ref["frame"] != game["frame"] or ref["row"] != game["row"]:
                fail(f"case={case} state={state} frame_or_row_mismatch")
            if ref["pixels"] != game["pixels"]:
                count = diff_pixels(ref["pixels"], game["pixels"])
                entry = {
                    "case": case,
                    "frame": ref["frame"],
                    "row": ref["row"],
                    "state": state,
                    "pixels": count,
                }
                mismatches.append(entry)
                print(
                    f"mismatch case={case} frame={ref['frame']} row={ref['row']} "
                    f"state={state} differing_pixels={count} expected=reference got=game"
                )
    if mismatches:
        first = mismatches[0]
        fail(
            f"frame={first['frame']} row={first['row']} case={first['case']} "
            f"state={first['state']} differing_pixels={first['pixels']} "
            f"expected=reference got=game"
        )
    print(f"PASS: check-line-redraw cases={len(expected)} pairs={len(pairs)} reference=refemu")


if __name__ == "__main__":
    try:
        main()
    except SystemExit:
        raise
    except Exception as exc:
        fail(f"internal_error={type(exc).__name__}")
