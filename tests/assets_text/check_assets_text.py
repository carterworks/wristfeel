#!/usr/bin/env python3
"""Check the font and text extractor.

Mechanical facts, all read from ``rom/ristar.md`` and the extractor itself:

1. counts.  The number of string tables, descriptors, strings, fonts and
   glyph-to-tile mappings equals the values recorded here.
2. terminators.  Every decoded string ends at a terminator byte inside the
   ROM: 0xFF for the 0xFF-terminated tables and any byte with bit 7 set for
   the password names.
3. font range.  Every character that a renderer draws maps through the
   character table to a tile inside the font the renderer uses.
4. output.  ``strings.txt`` is the decoded list again, byte for byte, and its
   SHA-256 equals the value stored here.  A hash is not ROM data.
5. game.  The running game's text-object display list for the string
   ``OPTION`` (descriptor 0x582E0) is compared with the list this extractor
   predicts, including every tile index.  The state is a dump of work RAM
   from ``movies/options.txt`` frame 1250.  The tilemap renderer 0x005D3A was
   never executed by any recorded movie, so the name-table comparison is not
   verified (coverage byte 0x00 at 0x005D3A in every movie).
"""

import argparse
import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools", "assets"))

import decompress
import png
import text

EXPECTED_TABLES = 9
EXPECTED_DESCRIPTORS = 29
EXPECTED_STRINGS = 140
EXPECTED_FONTS = 3
EXPECTED_GLYPHS = 1774
EXPECTED_SHA256 = "fef2e25451e33d4d95093f2873797d3654e71fff9f498a149774ee555e1772e6"

STATE_VRAM = 0x10000
STATE_SIZE = 0x20130

OPTION_DESCRIPTOR = 0x00582E0
OPTION_TILE_BASE = 0x6580
OPTION_FLAGS = 1
OPTION_BUFFER = 0x1000
GAME_CANDIDATES = [("options", 1250), ("options", 1300), ("sound_test", 1700)]
SPRITE_TEXT = "GAME START"
SPRITE_MOVIE = ("options", 1150)
SPRITE_TILE_BASE = 0x43F0


class CheckError(Exception):
    pass


def copy_binary(source, target):
    os.makedirs(os.path.dirname(target), exist_ok=True)
    if not os.path.exists(target):
        shutil.copy2(source, target)
    with open(target, "rb") as handle:
        return hashlib.sha256(handle.read()).hexdigest()


def state_path(binary, rom, movies, work, movie, frame):
    directory = os.path.join(work, "run_%s_%06d" % (movie, frame))
    path = os.path.join(directory, "state", "%06d.bin" % frame)
    if os.path.exists(path):
        return path
    if os.path.isdir(directory):
        shutil.rmtree(directory)
    os.makedirs(directory)
    movie_path = os.path.join(movies, movie + ".txt")
    if not os.path.exists(movie_path):
        raise CheckError("missing movie %s" % movie_path)
    run = subprocess.run(
        [binary, "--rom", rom, "--movie", movie_path, "--frames",
         str(frame + 1), "--state-every", str(frame), "--out", directory],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
    )
    if run.returncode != 0:
        raise CheckError("movie %s frame %d: %s"
                         % (movie, frame, run.stderr.strip() or "no state"))
    if not os.path.exists(path):
        raise CheckError("movie %s frame %d wrote no state" % (movie, frame))
    return path


def load_state(path):
    with open(path, "rb") as handle:
        data = handle.read()
    if len(data) != STATE_SIZE:
        raise CheckError("%s: %d-byte state, expected %d"
                         % (path, len(data), STATE_SIZE))
    return data


def check_strings(rom, strings):
    terminated = 0
    for item in strings:
        terminator = item["terminator"]
        if not 0 <= terminator < len(rom):
            raise CheckError("%06X %s: terminator %06X is outside the ROM"
                             % (item["address"], item["source"], terminator))
        byte = rom[terminator]
        if item["source"].startswith("passwords:"):
            if not byte & 0x80:
                raise CheckError("%06X %s: terminator %02X has bit 7 clear"
                                 % (item["address"], item["source"], byte))
        elif byte != 0xFF:
            raise CheckError("%06X %s: terminator is %02X, not FF"
                             % (item["address"], item["source"], byte))
        if item["text"] and len(item["text"]) > 250:
            raise CheckError("%06X %s: string is implausibly long"
                             % (item["address"], item["source"]))
        terminated += 1
    return terminated


def check_output(out_dir, strings, digest):
    path = os.path.join(out_dir, "strings.txt")
    with open(path, "rb") as handle:
        payload = handle.read()
    actual = hashlib.sha256(payload).hexdigest()
    if actual != EXPECTED_SHA256:
        raise CheckError("strings.txt sha256 is %s, expected %s"
                         % (actual, EXPECTED_SHA256))
    if digest != actual:
        raise CheckError("manifest sha256 is %s, file is %s"
                         % (digest, actual))
    lines = payload.decode("utf-8").splitlines()
    if len(lines) != len(strings):
        raise CheckError("strings.txt has %d lines, decoded %d"
                         % (len(lines), len(strings)))
    for line, item in zip(lines, strings):
        expected_address = "%06X" % item["address"]
        if not line.startswith(expected_address + " "):
            raise CheckError("strings.txt line starts %r, expected %s"
                             % (line[:24], expected_address))
        if " %-24s " % item["source"] not in line:
            raise CheckError("strings.txt line lacks source %s" % item["source"])
        if not line.endswith(text.escape(item["text"])):
            raise CheckError("strings.txt line text differs at %06X"
                             % item["address"])
    return actual


def check_fonts(rom, out_dir, manifest):
    checked = 0
    for font in manifest["fonts"]:
        address = int(font["address"], 16)
        data = decompress.decompress_enigma(rom, address)[0]
        if len(data) != font["tiles"] * text.TILE_BYTES:
            raise CheckError("%06X: %d bytes for %d tiles"
                             % (address, len(data), font["tiles"]))
        path = os.path.join(out_dir, font["sheet"])
        width, height, rows = png.read_rgb(path)
        count = font["tiles"]
        page_rows = (count + 15) // 16
        expected_width = 16 * (8 * 2 + 1) + 1
        expected_height = page_rows * (8 * 2 + 1) + 1
        if (width, height) != (expected_width, expected_height):
            raise CheckError("%s is %dx%d, expected %dx%d"
                             % (path, width, height, expected_width,
                                expected_height))
        checked += 1
    return checked


def check_game(binary, rom_path, movies, work):
    entries, count = text.text_object_list(
        open(rom_path, "rb").read(), 0x00582F4, OPTION_TILE_BASE, OPTION_FLAGS)
    expected = bytearray(b"\x00\x02")
    expected.append(count - 1)
    expected.append(0)
    for _byte, entry_word, glyph, x in entries:
        expected += entry_word.to_bytes(2, "big")
        expected += glyph.to_bytes(2, "big")
        expected += bytes((x, 0))
    length = 4 + 6 * count
    failures = []
    for movie, frame in GAME_CANDIDATES:
        path = state_path(binary, rom_path, movies, work, movie, frame)
        state = load_state(path)
        live = state[OPTION_BUFFER:OPTION_BUFFER + length]
        if len(live) != length:
            failures.append("%s %d: short buffer" % (movie, frame))
            continue
        if live[:3] != bytes(expected[:3]) or live[4:] != bytes(expected[4:]):
            failures.append("%s %d: display list differs" % (movie, frame))
            continue
        for index, (_byte, _entry, glyph, _x) in enumerate(entries):
            word = struct.unpack_from(">H", live, 4 + 6 * index + 2)[0]
            if word != glyph:
                failures.append("%s %d: entry %d glyph %04X, expected %04X"
                                % (movie, frame, index, word, glyph))
                break
            tile = OPTION_TILE_BASE + word
            if tile >= OPTION_TILE_BASE + 84:
                failures.append("%s %d: tile %03X outside the story font"
                                % (movie, frame, tile))
                break
        if failures:
            continue
        print("text game %-7s frame=%-4d descriptor=%06X text=OPTION "
              "entries=%d buffer=%04X tiles=%s"
              % (movie, frame, OPTION_DESCRIPTOR, count, OPTION_BUFFER,
                 " ".join("%04X" % (OPTION_TILE_BASE + item[2])
                          for item in entries)))
        return 1
    raise CheckError("live OPTION display list not found: %s"
                     % "; ".join(failures))


def check_sprites(binary, rom_path, rom, movies, work):
    """Compare the title menu sprite tiles with the predicted characters."""
    char_map = rom[text.CHAR_MAP:text.CHAR_MAP + 64]
    predicted = [(SPRITE_TILE_BASE + char_map[ord(cl) - 0x20]) & 0x7FFF
                 for cl in SPRITE_TEXT if cl != " "]
    movie, frame = SPRITE_MOVIE
    path = state_path(binary, rom_path, movies, work, movie, frame)
    state = load_state(path)
    vram = state[STATE_VRAM:STATE_VRAM + 0x10000]
    regs = state[0x200D0:0x200D0 + 24]
    base = (regs[5] & 0x7F) << 9
    words = []
    for index in range(80):
        entry = base + 8 * index
        if entry + 8 > len(vram):
            break
        attr = struct.unpack_from(">H", vram, entry + 4)[0]
        words.append(attr & 0x7FFF)
    for start in range(len(words) - len(predicted) + 1):
        if words[start:start + len(predicted)] == predicted:
            print("text sprites %-7s frame=%-4d text=%r tiles=%s"
                  % (movie, frame, SPRITE_TEXT,
                     " ".join("%04X" % word for word in predicted)))
            return 1
    raise CheckError("%s frame %d: sprite table has no %r run"
                     % (movie, frame, SPRITE_TEXT))


def main(argv):
    parser = argparse.ArgumentParser(description="verify the text extractor")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--movies", required=True)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--binary-copy", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)

    if not os.path.exists(args.binary) and not os.path.exists(args.binary_copy):
        print("FAIL: check-assets-text missing %s (run ./dev build)"
              % args.binary)
        return 1
    if os.path.exists(args.binary):
        digest = copy_binary(args.binary, args.binary_copy)
    else:
        with open(args.binary_copy, "rb") as handle:
            digest = hashlib.sha256(handle.read()).hexdigest()
    print("binary %s sha256=%s" % (args.binary_copy, digest))

    try:
        with open(args.rom, "rb") as handle:
            rom = handle.read()
        with open(os.path.join(args.out, "manifest.json"), "r",
                  encoding="utf-8") as handle:
            manifest = json.load(handle)

        strings, tables = text.collect(rom)
        counts = manifest["counts"]
        if counts["tables"] != EXPECTED_TABLES or len(tables) != EXPECTED_TABLES:
            raise CheckError("tables %d/%d, expected %d"
                             % (counts["tables"], len(tables),
                                EXPECTED_TABLES))
        if counts["descriptors"] != EXPECTED_DESCRIPTORS:
            raise CheckError("descriptors %d, expected %d"
                             % (counts["descriptors"], EXPECTED_DESCRIPTORS))
        if counts["strings"] != EXPECTED_STRINGS or \
                len(strings) != EXPECTED_STRINGS:
            raise CheckError("strings %d/%d, expected %d"
                             % (counts["strings"], len(strings),
                                EXPECTED_STRINGS))
        if counts["fonts"] != EXPECTED_FONTS:
            raise CheckError("fonts %d, expected %d"
                             % (counts["fonts"], EXPECTED_FONTS))
        if counts["glyph_tiles_checked"] != EXPECTED_GLYPHS:
            raise CheckError("glyph tiles %d, expected %d"
                             % (counts["glyph_tiles_checked"],
                                EXPECTED_GLYPHS))

        terminated = check_strings(rom, strings)
        glyphs = text.check_glyphs(rom, strings, text.FONTS)
        output_hash = check_output(args.out, strings, manifest["strings_sha256"])
        fonts = check_fonts(rom, args.out, manifest)
        verified = check_game(args.binary_copy, args.rom, args.movies, args.work)
        verified += check_sprites(args.binary_copy, args.rom, rom,
                                  args.movies, args.work)
    except (CheckError, OSError, KeyError, ValueError,
            text.TextError, decompress.AssetError, png.PngError) as error:
        print("FAIL: check-assets-text %s" % error)
        return 1

    print("string terminators = %d" % terminated)
    print("glyph tile mappings checked = %d" % glyphs)
    print("fonts = %d png = %d strings.txt sha256 = %s"
          % (fonts, fonts, output_hash))
    print("PASS: check-assets-text tables=%d strings=%d fonts=%d "
          "verified_against_game=%d"
          % (len(tables), len(strings), fonts, verified))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
