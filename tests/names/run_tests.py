#!/usr/bin/env python3
"""Unit tests for tools/names.py, on temporary database copies."""

import json
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
NAMES = os.path.join(ROOT, "tools", "names.py")

PROFILE = {
    "ram": {
        "FFE500": {
            "accesses": 2, "read": 1, "write": 1, "rmw": 0, "address": 0,
            "sizes": {"2": 2},
            "uses": [["004284", "004290", "read", 2],
                     ["004284", "004294", "write", 2]],
        },
        "FFE502": {
            "accesses": 1, "read": 0, "write": 0, "rmw": 0, "address": 1,
            "sizes": {"4": 1},
            "uses": [["0045AA", "0045AC", "address", 4]],
        },
        "FFE600": {
            "accesses": 1, "read": 1, "write": 0, "rmw": 0, "address": 0,
            "sizes": {"4": 1},
            "uses": [["004600", "004602", "read", 4]],
        },
    }
}

ANALYSIS = {"entries": [0x100, 0x200, 0x300]}


class Bed:
    def __init__(self):
        self.root = tempfile.mkdtemp(prefix="names-unit-")
        self.db = os.path.join(self.root, "db")
        self.profile = os.path.join(self.root, "profile.json")
        self.analysis = os.path.join(self.root, "analysis.json")
        self.lock = os.path.join(self.root, "lock")
        os.makedirs(self.db)
        with open(self.profile, "w", encoding="utf-8") as handle:
            json.dump(PROFILE, handle)
        with open(self.analysis, "w", encoding="utf-8") as handle:
            json.dump(ANALYSIS, handle)

    def run(self, command, *args, expect=0):
        argv = [
            sys.executable, NAMES, command,
            "--db", self.db, "--profile", self.profile,
            "--analysis", self.analysis, "--lock", self.lock,
        ] + list(args)
        result = subprocess.run(argv, capture_output=True, text=True)
        if result.returncode != expect:
            raise AssertionError(
                "expected exit %d, got %d\nstdout: %s\nstderr: %s"
                % (expect, result.returncode, result.stdout, result.stderr)
            )
        return result.stdout + result.stderr

    def read(self, name):
        path = os.path.join(self.db, name)
        with open(path, "r", encoding="utf-8") as handle:
            return handle.read()

    def write(self, name, text):
        with open(os.path.join(self.db, name), "w", encoding="utf-8") as handle:
            handle.write(text)

    def close(self):
        shutil.rmtree(self.root, ignore_errors=True)


def test_add_var_sorts_and_shows(bed):
    bed.run("add-var", "FFE600", "4", "sound_seed",
            "--evidence", "004600 reads a long seed")
    bed.run("add-var", "FFE500", "2", "frame_counter",
            "--evidence", "004284 increments the word each vint")
    text = bed.read("ram.txt")
    assert text.splitlines() == [
        "FFE500 2 frame_counter 004284 increments the word each vint",
        "FFE600 4 sound_seed 004600 reads a long seed",
    ], text
    shown = bed.run("show", "frame_counter")
    assert "ram FFE500 size=2 frame_counter" in shown, shown
    assert "static: accesses=2" in shown, shown
    listed = bed.run("list")
    assert "ram FFE500 2 frame_counter" in listed, listed


def test_refuses_invalid_names_and_ranges(bed):
    for name in ("Bad_Name", "1abc", "fn_thing", "thing_size", "while"):
        out = bed.run("add-var", "FFE500", "2", name,
                      "--evidence", "004284 uses it", expect=1)
        assert "invalid" in out or "reserved" in out or "keyword" in out, out
    for address in ("FEFFFF", "1000000"):
        out = bed.run("add-var", address, "2", "x",
                      "--evidence", "004284 uses it", expect=1)
        assert "outside" in out or "invalid" in out, out


def test_refuses_duplicates_and_overlap(bed):
    bed.run("add-var", "FFE500", "2", "first",
            "--evidence", "004284 uses it")
    out = bed.run("add-var", "FFE600", "2", "first",
                  "--evidence", "004284 uses it", expect=1)
    assert "already used" in out, out
    out = bed.run("add-var", "FFE501", "2", "second",
                  "--evidence", "004284 uses it", expect=1)
    assert "overlaps" in out, out


def test_size_conflict_needs_force(bed):
    out = bed.run("add-var", "FFE500", "1", "byte_at_word",
                  "--evidence", "004284 reads the word", expect=1)
    assert "contradicts" in out and "--force-size" in out, out
    out = bed.run("add-var", "FFE500", "1", "byte_at_word",
                  "--evidence", "004284 reads the word",
                  "--force-size", "the high byte is a separate flag")
    assert "added" in out, out
    text = bed.read("ram.txt")
    assert "the high byte is a separate flag" in text, text
    assert "size forced" in text, text


def test_evidence_is_required(bed):
    out = bed.run("add-var", "FFE500", "2", "nameless",
                  "--evidence", "", expect=1)
    assert "evidence" in out, out
    out = bed.run("add-var", "FFE500", "2", "nameless",
                  "--evidence", "the vint uses it", expect=1)
    assert "6-digit" in out, out


def test_function_entries_and_duplicates(bed):
    bed.run("add-func", "000100", "first_function",
            "--evidence", "000200 calls 000100")
    out = bed.run("add-func", "000120", "not_an_entry",
                  "--evidence", "000200 calls 000120", expect=1)
    assert "not a function entry" in out, out
    out = bed.run("add-func", "000101", "odd_address",
                  "--evidence", "000200 calls it", expect=1)
    assert "odd" in out, out
    out = bed.run("add-func", "000200", "first_function",
                  "--evidence", "000300 calls 000200", expect=1)
    assert "already used" in out, out
    shown = bed.run("show", "000100")
    assert "function 000100 first_function" in shown, shown


def test_structs_and_fields(bed):
    bed.run("add-struct", "context")
    bed.run("add-field", "context", "0x00", "4", "a0",
            "--evidence", "004284 saves a0 in the context")
    bed.run("add-field", "context", "0x04", "2", "sr",
            "--evidence", "004284 saves sr in the context")
    text = bed.read("structs.txt")
    assert text.splitlines() == [
        "struct context",
        "field context 0x00 4 a0 004284 saves a0 in the context",
        "field context 0x04 2 sr 004284 saves sr in the context",
    ], text
    bed.run("add-struct", "second_context")
    bed.run("add-field", "second_context", "0x00", "1", "a0",
            "--evidence", "0045AA saves a0 for the second context")
    out = bed.run("add-field", "context", "0x02", "2", "bad",
                  "--evidence", "004284 saves it", expect=1)
    assert "overlaps" in out, out
    out = bed.run("add-field", "missing", "0x00", "2", "x",
                  "--evidence", "004284 saves it", expect=1)
    assert "no struct" in out, out
    shown = bed.run("show", "context")
    assert "struct context size=0x6 fields=2" in shown, shown


def test_rename_and_remove(bed):
    bed.run("add-var", "FFE500", "2", "old_name",
            "--evidence", "004284 uses it")
    bed.run("add-struct", "context")
    bed.run("add-field", "context", "0x00", "4", "a0",
            "--evidence", "004284 saves a0")
    bed.run("rename", "old_name", "new_name")
    assert "new_name" in bed.read("ram.txt")
    bed.run("rename", "context", "saved_context")
    text = bed.read("structs.txt")
    assert "struct saved_context" in text, text
    assert "field saved_context 0x00 4 a0" in text, text
    bed.run("remove", "a0")
    assert "a0" not in bed.read("structs.txt")
    bed.run("remove", "FFE500")
    assert bed.read("ram.txt") == ""


def test_check_detects_broken_database(bed):
    bed.run("add-var", "FFE500", "2", "first",
            "--evidence", "004284 uses it")
    out = bed.run("check")
    assert "PASS: names-check" in out, out
    bed.write("ram.txt", bed.read("ram.txt") + "FFE500 2 other 004284 uses it\n")
    out = bed.run("check", expect=1)
    assert "FAIL" in out and "duplicate" in out, out


def test_check_detects_overlap_and_macro_collision(bed):
    bed.write("ram.txt",
              "FFE500 2 first 004284 uses it\n"
              "FFE501 2 second 004284 uses it\n")
    out = bed.run("check", expect=1)
    assert "overlap" in out, out
    bed.run("add-struct", "context")
    bed.run("add-field", "context", "0x00", "2", "value",
            "--evidence", "004284 reads the value")
    bed.write("ram.txt", "FFE500 2 context_value 004284 uses it\n")
    out = bed.run("check", expect=1)
    assert "collides" in out, out


def test_export_header(bed):
    bed.run("add-var", "FFE500", "2", "frame_counter",
            "--evidence", "004284 increments it")
    bed.run("add-var", "FFE502", "4*4", "tile_buffer",
            "--evidence", "004600 fills the buffer")
    bed.run("add-func", "000100", "first_function",
            "--evidence", "000200 calls 000100")
    bed.run("add-struct", "context")
    bed.run("add-field", "context", "0x00", "4", "a0",
            "--evidence", "004284 saves a0")
    out = bed.run("export-header", "--stdout")
    assert "#define frame_counter 0xFFE500u" in out, out
    assert "static inline uint16_t frame_counter_read(void)" in out, out
    assert "static inline void frame_counter_write(uint16_t value)" in out, out
    assert "#define frame_counter_size 2u" in out, out
    assert "#define tile_buffer_size 16u" in out, out
    assert "tile_buffer_read" not in out, out
    assert "#define first_function fn_000100" in out, out
    assert "#define first_function_addr 0x000100u" in out, out
    assert "void fn_000100(struct cpu *c);" in out, out
    assert "#define context_a0 0x00" in out, out
    assert "#define context_size 0x4" in out, out
    assert os.path.exists(bed.lock)


def main():
    tests = [
        ("add-var sorts and shows", test_add_var_sorts_and_shows),
        ("refuses invalid names and ranges", test_refuses_invalid_names_and_ranges),
        ("refuses duplicates and overlap", test_refuses_duplicates_and_overlap),
        ("size conflict needs force", test_size_conflict_needs_force),
        ("evidence is required", test_evidence_is_required),
        ("function entries and duplicates", test_function_entries_and_duplicates),
        ("structs and fields", test_structs_and_fields),
        ("rename and remove", test_rename_and_remove),
        ("check detects broken database", test_check_detects_broken_database),
        ("check detects overlap and macro collision",
         test_check_detects_overlap_and_macro_collision),
        ("export header", test_export_header),
    ]
    failures = 0
    for name, test in tests:
        bed = Bed()
        try:
            test(bed)
            print("ok %s" % name)
        except AssertionError as error:
            failures += 1
            print("not ok %s: %s" % (name, error))
        except Exception as error:
            failures += 1
            print("not ok %s: %s: %s" % (name, type(error).__name__, error))
        finally:
            bed.close()
    if failures:
        print("FAIL: check-names-unit %d of %d tests failed"
              % (failures, len(tests)))
        return 1
    print("PASS: check-names-unit tests=%d" % len(tests))
    return 0


if __name__ == "__main__":
    sys.exit(main())
