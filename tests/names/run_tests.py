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

ANALYSIS = {
    "entries": [0x100, 0x200, 0x300],
    "segments": [{"base": 0, "size": 0x1000, "name": "rom"}],
    "functions": [
        {"entry": 0x100, "insns": [[0x100, 2], [0x102, 4]]},
        {"entry": 0x200, "insns": [[0x200, 2]]},
        {"entry": 0x300, "insns": [[0x300, 2]]},
    ],
    "jump_tables": [
        {"site": 0x106, "base": 0x400, "kind": "offset", "idiom": "a",
         "stride": 2, "targets": [0x100, 0x200, 0x300]},
        {"site": 0x202, "base": 0x500, "kind": "branch", "idiom": "b",
         "stride": 4, "targets": [0x500, 0x504]},
    ],
}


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


def add_rom(bed, *args, expect=0):
    return bed.run("add-rom", *args, expect=expect)


def test_add_rom_and_header(bed):
    add_rom(bed, "000400", "jump-table", "3*2", "mode_table",
            "--evidence", "000100 adds the word at 2*mode to 000400")
    add_rom(bed, "000600", "table", "-", "sine_table",
            "--evidence", "000200 reads words from 000600")
    add_rom(bed, "000700", "string", "12", "title_text",
            "--evidence", "000300 renders 000700")
    assert bed.read("rom.txt").splitlines() == [
        "000400 jump-table 3*2 mode_table 000100 adds the word at 2*mode to 000400",
        "000600 table - sine_table 000200 reads words from 000600",
        "000700 string 12 title_text 000300 renders 000700",
    ], bed.read("rom.txt")
    out = bed.run("export-header", "--stdout")
    for line in ("#define mode_table 0x000400u", "#define mode_table_size 6u",
                 "#define mode_table_count 3u", "#define sine_table 0x000600u",
                 "#define title_text_size 12u"):
        assert line in out, (line, out)
    assert "sine_table_size" not in out and "title_text_count" not in out, out
    assert "rom 000600 table size=- sine_table" in bed.run("show", "sine_table")
    assert "rom 000400 jump-table 3*2 mode_table" in bed.run("list")
    assert "PASS: names-check" in bed.run("check")
    assert "rom_symbols=3" in bed.run("stats")


def test_add_rom_refusals(bed):
    bed.run("add-var", "FFE500", "2", "taken_table",
            "--evidence", "004284 uses it")
    add_rom(bed, "000600", "table", "4", "first_table",
            "--evidence", "000200 reads 000600")
    cases = [
        (("000800", "table", "4", "no_suffix"), "must end with"),
        (("000800", "table", "4", "obj_table"), "banned prefix"),
        (("000800", "data", "4", "blob_size"), "reserved suffix"),
        (("000800", "kinda", "4", "x_table"), "invalid ROM kind"),
        (("000100", "table", "4", "entry_table"), "function entry"),
        (("000104", "table", "2", "inside_table"), "inside the instruction"),
        (("0000FE", "table", "4", "covers_table"), "contains the decoded"),
        (("000602", "table", "2", "second_table"), "overlaps"),
        (("000FFE", "table", "4", "tail_table"), "past the end"),
        (("400000", "table", "4", "far_table"), "outside the cartridge"),
        (("000800", "jump-table", "2*2", "lost_table"), "no address or offset"),
        (("000500", "jump-table", "2*4", "branch_table"), "no address or offset"),
        (("000400", "jump-table", "4*2", "long_table"), "bounds the table"),
        (("000400", "jump-table", "3*4", "wide_table"), "entries are 2 bytes"),
        (("000801", "table", "2*2", "odd_table"), "odd address"),
        (("000800", "table", "4", "taken_table"), "already used"),
    ]
    for args, message in cases:
        out = add_rom(bed, *args, "--evidence", "000200 reads it", expect=1)
        assert message in out, (args, out)
    out = add_rom(bed, "000800", "table", "4", "quiet_table",
                  "--evidence", "no address here", expect=1)
    assert "6-digit" in out, out
    out = bed.run("add-var", "FFE600", "4", "first_table",
                  "--evidence", "004600 uses it", expect=1)
    assert "already used" in out or "collides" in out, out


def test_check_rejects_bad_rom_file(bed):
    bed.write("rom.txt", "000700 table - b_table 000200 reads it\n"
                         "000600 table - a_table 000200 reads it\n")
    out = bed.run("check", expect=1)
    assert "not sorted" in out, out
    bed.write("rom.txt", "000600 table a_table 000200 reads it\n")
    out = bed.run("check", expect=1)
    assert "invalid ROM size" in out or "expected" in out, out
    bed.write("rom.txt", "000100 table - a_table 000200 reads it\n")
    out = bed.run("check", expect=1)
    assert "function entry" in out, out


def test_rename_keeps_alias(bed):
    bed.run("add-func", "000100", "script_run",
            "--evidence", "000200 calls 000100")
    out = bed.run("rename", "script_run", "sprite_build", "--keep-alias",
                  "--evidence", "000200 calls 000100, which builds sprites")
    assert "alias script_run kept" in out, out
    assert bed.read("functions.txt") == \
        "000100 sprite_build 000200 calls 000100, which builds sprites\n"
    assert bed.read("aliases.txt").startswith("script_run sprite_build "), \
        bed.read("aliases.txt")
    header = bed.run("export-header", "--stdout")
    assert "#define script_run sprite_build" in header, header
    assert "/* deprecated: script_run is the old spelling of sprite_build */" \
        in header, header
    assert "#define script_run_addr sprite_build_addr" in header, header
    assert "PASS: names-check" in bed.run("check")
    bed.run("rename", "sprite_build", "sprite_table_build")
    assert bed.read("aliases.txt").startswith("script_run sprite_table_build "), \
        bed.read("aliases.txt")
    out = bed.run("add-func", "000200", "script_run",
                  "--evidence", "000300 calls 000200", expect=1)
    assert "collides" in out or "already" in out, out
    out = bed.run("remove", "sprite_table_build", expect=1)
    assert "alias" in out, out
    bed.write("aliases.txt", "gone missing_name 000100 was renamed\n")
    out = bed.run("check", expect=1)
    assert "not a variable, function, ROM symbol or struct field" in out, out


def test_field_accessors(bed):
    bed.run("add-struct", "slot")
    bed.run("add-field", "slot", "0x00", "1", "flags",
            "--evidence", "004284 tests the byte")
    bed.run("add-field", "slot", "0x1C", "2", "velocity_x",
            "--evidence", "004284 decays the word")
    bed.run("add-field", "slot", "0x20", "4", "position",
            "--evidence", "004284 adds the long")
    bed.run("add-field", "slot", "0x24", "3", "triple",
            "--evidence", "004284 copies three bytes")
    bed.run("add-field", "slot", "0x28", "2*2", "pair",
            "--evidence", "004284 reads two words")
    out = bed.run("export-header", "--stdout")
    for line in (
        "#define slot_velocity_x 0x1C",
        "static inline uint8_t slot_flags_read(uint32_t base)",
        "static inline void slot_flags_write(uint32_t base, uint8_t value)",
        "  return rd16(base + (uint32_t)slot_velocity_x);",
        "  wr32(base + (uint32_t)slot_position, value);",
    ):
        assert line in out, (line, out)
    assert "slot_triple_read" not in out and "slot_pair_read" not in out, out
    assert "field_accessors=3" in bed.run("stats")
    bed.write("ram.txt", "FFE500 2 slot_flags 004284 uses it\n")
    out = bed.run("check", expect=1)
    assert "collides" in out, out


def test_rename_field_keeps_alias(bed):
    bed.run("add-struct", "channel")
    bed.run("add-field", "channel", "0x0A", "1", "envelope",
            "--evidence", "004284 masks the byte with 0x7F")
    out = bed.run("rename", "envelope", "modulation_control", "--keep-alias",
                  "--evidence", "004284 masks bits 0-6 and tests bit 7")
    assert "alias channel_envelope kept" in out, out
    assert bed.read("aliases.txt").startswith(
        "channel_envelope channel_modulation_control deprecated: field "
        "channel 0x0A was renamed"), bed.read("aliases.txt")
    header = bed.run("export-header", "--stdout")
    for line in ("#define channel_envelope channel_modulation_control",
                 "#define channel_envelope_read channel_modulation_control_read",
                 "#define channel_envelope_write channel_modulation_control_write"):
        assert line in header, (line, header)
    assert "PASS: names-check" in bed.run("check")
    bed.run("rename", "channel", "voice")
    assert bed.read("aliases.txt").startswith(
        "channel_envelope voice_modulation_control "), bed.read("aliases.txt")
    assert "PASS: names-check" in bed.run("check")
    out = bed.run("remove", "modulation_control", expect=1)
    assert "alias" in out, out
    out = bed.run("add-field", "voice", "0x0B", "1", "x",
                  "--evidence", "004284 reads it")
    bed.run("add-struct", "channel")
    out = bed.run("add-field", "channel", "0x0A", "1", "envelope",
                  "--evidence", "004284 reads it", expect=1)
    assert "collides" in out, out


def test_header_write_is_atomic_and_stable(bed):
    bed.run("add-var", "FFE500", "2", "frame_counter",
            "--evidence", "004284 increments it")
    out_path = os.path.join(bed.root, "gen", "names.h")
    first = bed.run("export-header", "--out", out_path)
    assert "wrote" in first, first
    stamp = os.stat(out_path).st_mtime_ns
    second = bed.run("export-header", "--out", out_path)
    assert "unchanged" in second, second
    assert os.stat(out_path).st_mtime_ns == stamp
    assert os.listdir(os.path.dirname(out_path)) == ["names.h"]
    assert bed.run("export-header", "--stdout") == \
        bed.run("export-header", "--stdout")


def test_add_overlay(bed):
    bed.run("add-var", "FFE700", "2", "level_timer",
            "--evidence", "004284 counts it down")
    out = bed.run("add-overlay", "menu_scratch", "FFE702", "2", "menu_cursor",
                  "--evidence", "004600 moves the cursor")
    assert "added overlay menu_scratch FFE702 2 menu_cursor" in out, out
    bed.run("add-overlay", "gameplay_e_scratch", "FFE700", "4", "e_record",
            "--evidence", "03583C reads the record pointer")
    bed.run("add-overlay", "gameplay_e_scratch", "FFE704", "2*4", "e_targets",
            "--evidence", "035848 fills the targets")
    assert bed.read("overlays.txt").splitlines() == [
        "gameplay_e_scratch FFE700 4 e_record 03583C reads the record pointer",
        "gameplay_e_scratch FFE704 2*4 e_targets 035848 fills the targets",
        "menu_scratch FFE702 2 menu_cursor 004600 moves the cursor",
    ], bed.read("overlays.txt")
    assert bed.read("ram.txt") == "FFE700 2 level_timer 004284 counts it down\n"
    shown = bed.run("show", "FFE702")
    assert shown.splitlines() == [
        "overlay gameplay_e_scratch FFE700 size=4 e_record",
        "  evidence: 03583C reads the record pointer",
        "overlay menu_scratch FFE702 size=2 menu_cursor",
        "  evidence: 004600 moves the cursor",
        "  static: no absolute access",
    ], shown
    shown = bed.run("show", "FFE700").splitlines()
    assert shown[0] == "ram FFE700 size=2 level_timer", shown
    assert shown[2] == "overlay gameplay_e_scratch FFE700 size=4 e_record", shown
    assert "overlay gameplay_e_scratch FFE704 size=2*4 e_targets" \
        in bed.run("show", "e_targets")
    assert "overlay menu_scratch FFE702 2 menu_cursor" in bed.run("list")
    assert "overlays=3" in bed.run("stats")
    assert "PASS: names-check" in bed.run("check")


def test_overlay_refusals(bed):
    bed.run("add-overlay", "gameplay_e_scratch", "FFE700", "4", "e_record",
            "--evidence", "03583C reads the record pointer")
    out = bed.run("add-overlay", "gameplay_e_scratch", "FFE702", "2", "e_low",
                  "--evidence", "03583C reads it", expect=1)
    assert "overlaps FFE700 (e_record) in group gameplay_e_scratch" in out, out
    bed.run("add-var", "FFE710", "2", "level_timer",
            "--evidence", "004284 counts it down")
    bed.run("add-func", "000100", "first_function",
            "--evidence", "000200 calls 000100")
    bed.run("add-struct", "context")
    bed.run("add-field", "context", "0x00", "2", "value",
            "--evidence", "004284 reads the value")
    for taken in ("level_timer", "first_function", "context_value", "context",
                  "e_record"):
        out = bed.run("add-overlay", "menu_scratch", "FFE720", "2", taken,
                      "--evidence", "004600 uses it", expect=1)
        assert "already used" in out or "collides" in out, (taken, out)
    for args, message in (
        (("Menu", "FFE720", "2", "menu_value"), "invalid overlay group"),
        (("menu_scratch", "FE0000", "2", "menu_value"), "outside the work RAM"),
        (("menu_scratch", "FFE720", "2", "menu_size"), "reserved suffix"),
    ):
        out = bed.run("add-overlay", *args, "--evidence", "004600 uses it",
                      expect=1)
        assert message in out, (args, out)
    out = bed.run("add-overlay", "menu_scratch", "FFE720", "2", "menu_value",
                  "--evidence", "the menu uses it", expect=1)
    assert "6-digit" in out, out
    out = bed.run("add-overlay", "menu_scratch", "FFE500", "1", "menu_flag",
                  "--evidence", "004284 reads it", expect=1)
    assert "contradicts" in out and "--force-size" in out, out
    bed.run("add-overlay", "menu_scratch", "FFE500", "1", "menu_flag",
            "--evidence", "004284 reads it",
            "--force-size", "the menu uses only the high byte")
    assert "[size forced: the menu uses only the high byte]" \
        in bed.read("overlays.txt")
    out = bed.run("add-var", "FFE730", "2", "e_record",
                  "--evidence", "004284 uses it", expect=1)
    assert "collides" in out, out
    out = bed.run("add-alias", "e_record", "level_timer",
                  "--evidence", "004284 uses it", expect=1)
    assert "live name" in out, out
    assert "PASS: names-check" in bed.run("check")


def test_check_rejects_bad_overlay_file(bed):
    bed.write("overlays.txt",
              "menu_scratch FFE700 2 menu_cursor 004600 moves it\n"
              "menu_scratch FFE702 two menu_row 004600 moves it\n")
    out = bed.run("check", expect=1)
    assert "overlays.txt:2: invalid size 'two'" in out, out
    bed.write("overlays.txt",
              "menu_scratch FFE700 4 menu_cursor 004600 moves it\n"
              "menu_scratch FFE702 2 menu_row 004600 moves it\n")
    out = bed.run("check", expect=1)
    assert "overlays FFE700 and FFE702 of group menu_scratch overlap" in out, out
    bed.write("overlays.txt",
              "menu_scratch FFE700 4 menu_cursor 004600 moves it\n"
              "other_scratch FFE702 2 menu_cursor 004600 moves it\n")
    out = bed.run("check", expect=1)
    assert "name 'menu_cursor' is used by both" in out, out
    bed.write("overlays.txt",
              "other_scratch FFE702 2 other_row 004600 moves it\n"
              "menu_scratch FFE700 4 menu_cursor 004600 moves it\n")
    out = bed.run("check", expect=1)
    assert "overlays.txt:2: overlay entries not sorted" in out, out
    bed.write("overlays.txt",
              "menu_scratch FFE700 4 menu_cursor 004600 moves it\n"
              "other_scratch FFE702 2 other_row 004600 moves it\n")
    bed.write("ram.txt", "FFE700 2 level_timer 004284 counts it\n")
    assert "PASS: names-check" in bed.run("check")


def test_overlay_header(bed):
    bed.run("add-var", "FFE700", "2", "level_timer",
            "--evidence", "004284 counts it down")
    bed.run("add-overlay", "gameplay_e_scratch", "FFE700", "4", "e_record",
            "--evidence", "03583C reads the record pointer")
    bed.run("add-overlay", "gameplay_e_scratch", "FFE704", "2*4", "e_targets",
            "--evidence", "035848 fills the targets")
    out = bed.run("export-header", "--stdout")
    for line in ("#define e_record 0xFFE700u", "#define e_record_size 4u",
                 "static inline uint32_t e_record_read(void)",
                 "  return rd32((uint32_t)e_record);",
                 "static inline void e_record_write(uint32_t value)",
                 "  wr32((uint32_t)e_record, value);",
                 "#define e_targets 0xFFE704u", "#define e_targets_size 8u",
                 "#define level_timer 0xFFE700u"):
        assert line in out, (line, out)
    assert "e_targets_read" not in out, out
    assert out.index("level_timer_write") < out.index("#define e_record ")


def test_overlay_rename_and_remove(bed):
    bed.run("add-var", "FFE700", "2", "level_timer",
            "--evidence", "004284 counts it down")
    bed.run("add-overlay", "gameplay_e_scratch", "FFE700", "2", "e_count",
            "--evidence", "03583C counts it")
    bed.run("add-overlay", "menu_scratch", "FFE700", "2", "menu_count",
            "--evidence", "004600 counts it")
    out = bed.run("rename", "e_count", "e_remaining", "--keep-alias")
    assert "alias e_count kept" in out, out
    assert "gameplay_e_scratch FFE700 2 e_remaining 03583C counts it" \
        in bed.read("overlays.txt"), bed.read("overlays.txt")
    assert bed.read("aliases.txt") == ("e_count e_remaining deprecated: overlay "
                                       "gameplay_e_scratch FFE700 was renamed "
                                       "to e_remaining\n"), bed.read("aliases.txt")
    header = bed.run("export-header", "--stdout")
    for line in ("#define e_count e_remaining", "#define e_count_size e_remaining_size",
                 "#define e_count_read e_remaining_read",
                 "#define e_count_write e_remaining_write"):
        assert line in header, (line, header)
    assert "PASS: names-check" in bed.run("check")
    out = bed.run("remove", "e_remaining", expect=1)
    assert "alias" in out, out
    bed.run("remove", "e_count")
    out = bed.run("remove", "e_remaining")
    assert "removed overlay gameplay_e_scratch FFE700 e_remaining" in out, out
    out = bed.run("remove", "FFE700")
    assert "removed ram FFE700 level_timer" in out, out
    out = bed.run("remove", "FFE700")
    assert "removed overlay menu_scratch FFE700 menu_count" in out, out
    assert bed.read("overlays.txt") == "" and bed.read("ram.txt") == ""
    bed.run("add-overlay", "a_scratch", "FFE700", "2", "a_count",
            "--evidence", "03583C counts it")
    bed.run("add-overlay", "b_scratch", "FFE700", "2", "b_count",
            "--evidence", "004600 counts it")
    out = bed.run("remove", "FFE700", expect=1)
    assert "several groups" in out, out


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
        ("add-rom and header", test_add_rom_and_header),
        ("add-rom refusals", test_add_rom_refusals),
        ("check rejects a bad rom file", test_check_rejects_bad_rom_file),
        ("rename keeps an alias", test_rename_keeps_alias),
        ("field accessors", test_field_accessors),
        ("rename of a field keeps an alias", test_rename_field_keeps_alias),
        ("header write is atomic and stable",
         test_header_write_is_atomic_and_stable),
        ("add-overlay", test_add_overlay),
        ("overlay refusals", test_overlay_refusals),
        ("check rejects a bad overlay file", test_check_rejects_bad_overlay_file),
        ("overlay header", test_overlay_header),
        ("overlay rename and remove", test_overlay_rename_and_remove),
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
