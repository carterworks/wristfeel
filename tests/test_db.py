#!/usr/bin/env python3
"""Tests for tools/db.py. Run with: python3 tests/test_db.py"""

import json
import os
import re
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DB_TOOL = os.path.join(ROOT, "tools", "db.py")
DB_FILES = ("entries.txt", "indirect.txt", "names.json")
EDGE_LINE_RE = re.compile(r"^[jcv] [0-9A-F]{6} [0-9A-F]{6}$")


def run(db, *args):
    return subprocess.run(
        [sys.executable, DB_TOOL, "--db", db] + list(args),
        capture_output=True,
        text=True,
    )


def snapshot(db):
    result = {}
    for name in DB_FILES:
        path = os.path.join(db, name)
        if os.path.exists(path):
            with open(path, "rb") as handle:
                result[name] = handle.read()
        else:
            result[name] = None
    return result


def db_file(db, name):
    with open(os.path.join(db, name), "r", encoding="utf-8") as handle:
        return handle.read()


def assert_equal(actual, expected, label):
    if actual != expected:
        raise AssertionError("%s: expected %r, got %r" % (label, expected, actual))


def assert_true(condition, label):
    if not condition:
        raise AssertionError(label)


def test_empty_database_passes():
    with tempfile.TemporaryDirectory() as tmp:
        result = run(tmp, "check")
        assert_equal(result.returncode, 0, "check exit code")
        assert_true(
            "PASS: db-check entries=0 edges=0 functions=0 ram=0" in result.stdout,
            "check output: %r" % result.stdout,
        )


def test_import_edges():
    with tempfile.TemporaryDirectory() as tmp:
        source = os.path.join(tmp, "edges_input.txt")
        with open(source, "w", encoding="utf-8") as handle:
            handle.write(
                "j 001000 002000\n"
                "c 001004 002000\n"
                "r 001008 00100C\n"
                "x FFEA70 FFEA70\n"
                "j 001010 FFEA70\n"
                "c 001014 002001\n"
                "J 00100A 0000300a\n"
            )
        result = run(tmp, "import-edges", source)
        assert_equal(result.returncode, 0, "import exit code")
        assert_true("imported 3 new, 3 total" in result.stdout, "import count: %r" % result.stdout)
        assert_true("skipped j 001010 FFEA70" in result.stdout, "ram skip: %r" % result.stdout)
        assert_true("skipped c 001014 002001" in result.stdout, "odd skip: %r" % result.stdout)
        assert_true("skipped r" not in result.stdout, "kind r must be ignored")
        assert_true("skipped x" not in result.stdout, "kind x must be ignored")

        lines = db_file(tmp, "indirect.txt").splitlines()
        assert_equal(len(lines), 3, "edge line count")
        assert_equal(
            lines,
            ["j 001000 002000", "c 001004 002000", "j 00100A 00300A"],
            "edge file content",
        )
        for line in lines:
            assert_true(EDGE_LINE_RE.match(line) is not None, "edge syntax %r" % line)
        order = [(int(parts[1], 16), int(parts[2], 16), parts[0]) for parts in (line.split() for line in lines)]
        assert_equal(order, sorted(order), "edge sort order")

        again = run(tmp, "import-edges", source)
        assert_equal(again.returncode, 0, "second import exit code")
        assert_true("imported 0 new, 3 total" in again.stdout, "second import count: %r" % again.stdout)

        checked = run(tmp, "check")
        assert_equal(checked.returncode, 0, "check exit code")


def test_happy_paths_and_errors():
    with tempfile.TemporaryDirectory() as tmp:
        result = run(tmp, "add-entry", "001234", "reset", "handler")
        assert_equal(result.returncode, 0, "add-entry exit code")
        assert_equal(db_file(tmp, "entries.txt"), "001234 reset handler\n", "entry content")

        result = run(tmp, "name-function", "001234", "reset_handler")
        assert_equal(result.returncode, 0, "name-function exit code")
        names = json.loads(db_file(tmp, "names.json"))
        assert_equal(names["functions"], {"001234": "reset_handler"}, "function names")

        result = run(tmp, "name-ram", "FF0000", "2", "frame_counter", "increments", "each", "frame")
        assert_equal(result.returncode, 0, "name-ram exit code")
        names = json.loads(db_file(tmp, "names.json"))
        assert_equal(
            names["ram"],
            {"FF0000": {"name": "frame_counter", "size": 2, "note": "increments each frame"}},
            "ram names",
        )

        checked = run(tmp, "check")
        assert_equal(checked.returncode, 0, "check after happy paths")
        assert_true(
            "PASS: db-check entries=1 edges=0 functions=1 ram=1" in checked.stdout,
            "check counts: %r" % checked.stdout,
        )

        errors = [
            ("add-entry", "001235", "odd_address"),
            ("add-entry", "200000", "outside_rom"),
            ("name-function", "001238", "Foo"),
            ("name-function", "001238", "f_bad"),
            ("name-function", "001238", "reset_handler"),
            ("name-ram", "00FF00", "2", "other_counter"),
            ("name-ram", "FF0004", "0", "zero_size"),
        ]
        for args in errors:
            before = snapshot(tmp)
            failed = run(tmp, *args)
            assert_equal(failed.returncode, 1, "%r exit code" % (args,))
            assert_true("ERROR:" in failed.stderr, "%r error output: %r" % (args, failed.stderr))
            assert_equal(snapshot(tmp), before, "%r must not change files" % (args,))


def test_check_reports_bad_line():
    with tempfile.TemporaryDirectory() as tmp:
        added = run(tmp, "add-edge", "j", "001000", "002000")
        assert_equal(added.returncode, 0, "add-edge exit code")
        path = os.path.join(tmp, "indirect.txt")
        with open(path, "a", encoding="utf-8") as handle:
            handle.write("garbage line here\n")
        result = run(tmp, "check")
        output = result.stdout + result.stderr
        assert_equal(result.returncode, 1, "check exit code")
        assert_true("indirect.txt:2:" in output, "file and line: %r" % output)
        assert_true("FAIL: db-check" in output, "fail line: %r" % output)


TESTS = (
    ("empty-database", test_empty_database_passes),
    ("import-edges", test_import_edges),
    ("happy-paths-and-errors", test_happy_paths_and_errors),
    ("check-reports-bad-line", test_check_reports_bad_line),
)


def main():
    failed = 0
    for name, test in TESTS:
        try:
            test()
        except Exception as error:
            failed += 1
            print("FAIL %s: %s" % (name, error))
        else:
            print("ok %s" % name)
    if failed:
        print("FAIL: check-db %d failed" % failed)
        return 1
    print("PASS: check-db")
    return 0


if __name__ == "__main__":
    sys.exit(main())
