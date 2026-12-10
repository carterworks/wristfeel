#!/usr/bin/env python3
"""Verify the level extractors against the game's own translated routines.

Layer 1: every one of the 40 object placement lists is loaded by 042BAE, the
exact game path (palette group at 003084, Enigma to FF9000, walker 0425FE into
FFFFC200).  Layer 2: every reachable stage's row-run block map, block
definitions and two tile attribute tables are produced by 01430A and 004BBE
and compared byte for byte.  Layer 3: every main stage's 004916 tile stream is
decoded by the translated routine and compared with tools/assets/maps.py.

A private copy of build/ristar-headless runs the level1 movie past the round 1
load and the layout, object table, palette, attribute tables and two VRAM
uploads are compared with the extractor; a movie part that does not run fails
the check.
"""

import argparse
import json
import os
import shutil
import struct
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools", "assets"))

import decompress
import levels
import maps

STATE_FRAMES = (1720, 1750, 1800)
MOVIE = os.path.join(ROOT, "movies", "level1.txt")


class Result:
    def __init__(self):
        self.groups = {}
        self.failures = []
        self.stage_checks = {}

    def add(self, group, key, ok, detail="", stage=None):
        entry = self.groups.setdefault(group, [0, 0])
        entry[0] += 1
        if ok:
            entry[1] += 1
        else:
            self.failures.append("%s: %s" % (key, detail))
        if stage is not None:
            self.stage_checks.setdefault(stage, []).append(ok)
        return ok

    def summary(self):
        for name in sorted(self.groups):
            total, good = self.groups[name]
            print("%-34s %d/%d" % (name, good, total))

    def verified_stages(self, limit):
        return sum(1 for stage in range(limit)
                   if self.stage_checks.get(stage)
                   and all(self.stage_checks[stage]))


def first_difference(produced, expected):
    for index in range(min(len(produced), len(expected))):
        if produced[index] != expected[index]:
            return "first difference at %d: %02X != %02X" % (
                index, produced[index], expected[index])
    if len(produced) != len(expected):
        return "length %d != %d" % (len(produced), len(expected))
    return ""


def read_file(path):
    with open(path, "rb") as handle:
        return handle.read()


def tile_stream(rom, source):
    return b"".join(bytes.fromhex(word)
                    for word in maps.decode_tile_graphics(rom, source)["words"])


def run_jobs(args, jobs):
    job_path = os.path.join(args.work, "jobs.txt")
    with open(job_path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(jobs))
        handle.write("\n")
    run = subprocess.run([args.runner, args.rom, job_path],
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                         text=True)
    if run.returncode != 0:
        print("runner failed: %s" % run.stderr.strip())
        return False
    print("runner: %s" % run.stdout.strip())
    return True


def movie_check(work, rom_path, document, result):
    binary = os.path.join(ROOT, "build", "assets", "bin4", "ristar-headless")
    source = os.path.join(ROOT, "build", "ristar-headless")
    if not os.path.isfile(binary) or (
            os.path.isfile(source)
            and os.path.getmtime(source) > os.path.getmtime(binary)):
        if not os.path.isfile(source):
            print("movie: no private game binary, in-situ check skipped")
            return False
        os.makedirs(os.path.dirname(binary), exist_ok=True)
        shutil.copy2(source, binary)
    movie_out = os.path.join(work, "movie")
    if os.path.isdir(movie_out):
        shutil.rmtree(movie_out)
    rom = read_file(rom_path)
    run = subprocess.run(
        [binary, "--rom", rom_path, "--movie", MOVIE, "--out", movie_out,
         "--frames", str(STATE_FRAMES[-1] + 10), "--state-every", "10"],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    if run.returncode != 0:
        print("movie: run failed: %s" % run.stderr.strip())
        return False
    objects = decompress.decode(rom, "enigma",
                                int(document["objects"]["source"], 16))["data"]
    state_words = bytearray()
    for word in document["objects"]["state_words"]:
        state_words += struct.pack(">H", int(word, 16)) + b"\x00\x00"
    block_map = maps.decode_rowrun(
        rom, int(document["layout"]["block_map_source"], 16))[0]
    block_definitions = decompress.decode(
        rom, "enigma",
        int(document["layout"]["block_definition_source"], 16))["data"]
    palette = bytes.fromhex("".join(document["palette"]["words"]))
    attr_bytes = decompress.decode(
        rom, "enigma",
        int(document["tile_attributes"]["bytes"]["source"], 16))["data"]
    attr_words = decompress.decode(
        rom, "enigma",
        int(document["tile_attributes"]["words"]["source"], 16))["data"]
    tiles = decompress.decode(
        rom, "enigma", int(document["graphics"]["tiles"]["source"], 16))["data"]
    background = tile_stream(
        rom, int(document["graphics"]["background"]["source"], 16))

    checks = []
    frame = STATE_FRAMES[0]
    data = read_file(os.path.join(work, "movie", "state", "%06d.bin" % frame))
    ram = data[:0x10000]
    checks += [
        ("movie objects FF9000", ram[0x9000:0x9000 + len(objects)], objects),
        ("movie object state FFFFC200", ram[0xC200:0xC200 + len(state_words)],
         bytes(state_words)),
        ("movie object pointer FFFFC5FC", ram[0xC5FC:0xC600], b"\xFF\xFF\x90\x02"),
    ]
    frame = STATE_FRAMES[1]
    data = read_file(os.path.join(work, "movie", "state", "%06d.bin" % frame))
    ram = data[:0x10000]
    checks += [
        ("movie block map FFFFA400", ram[0xA400:0xA400 + 0x200], block_map),
        ("movie block definitions FF0000",
         ram[0x0000:0x0000 + len(block_definitions)], block_definitions),
    ]
    frame = STATE_FRAMES[2]
    data = read_file(os.path.join(work, "movie", "state", "%06d.bin" % frame))
    ram = data[:0x10000]
    vram = data[0x10000:0x20000]
    cram = data[0x20000:0x20080]
    checks += [
        ("movie tile attribute bytes FFFFB000",
         ram[0xB000:0xB000 + len(attr_bytes)], attr_bytes),
        ("movie tile attribute words FFFFB200",
         ram[0xB200:0xB200 + len(attr_words)], attr_words),
        ("movie palette FFEF00", ram[0xEF00:0xEF00 + 0x40], palette[:0x40]),
        ("movie palette CRAM", cram[:0x1E], palette[:0x1E]),
        ("movie scroll limits FFF000",
         ram[0xF000:0xF002] + ram[0xF008:0xF00A],
         struct.pack(">HH", document["scroll_limits"]["width"],
                     document["scroll_limits"]["height"])),
        ("movie start and bounds",
         ram[0xE504:0xE506] + ram[0xE5AE:0xE5B0] + ram[0xE506:0xE508]
         + ram[0xE508:0xE50A],
         struct.pack(">HHHH", document["start"]["start_x"],
                     document["start"]["right_bound"],
                     document["start"]["start_y"],
                     document["start"]["bottom_bound"])),
        ("movie stage ids", ram[0xE57D:0xE57E] + ram[0xE500:0xE502],
         bytes([document["stage"], document["stage"], 0])),
        ("movie stage tiles VRAM 3860", vram[0x3860:0x3860 + len(tiles)], tiles),
        ("movie background VRAM 6480",
         vram[0x6480:0x6480 + len(background)], background),
    ]
    ok = True
    for name, produced, expected in checks:
        detail = first_difference(produced, expected)
        ok = result.add("movie level 0", name, detail == "", detail, 0) and ok
    return ok


def main(argv):
    parser = argparse.ArgumentParser(description="verify the level extractors")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--runner", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--levels", required=True)
    parser.add_argument("--no-movie", action="store_true")
    args = parser.parse_args(argv)

    try:
        with open(args.rom, "rb") as handle:
            rom = handle.read()
    except OSError as error:
        print("FAIL: check-assets-levels cannot read ROM: %s" % error)
        return 1
    if not os.path.isfile(args.runner):
        print("FAIL: check-assets-levels no runner at %s" % args.runner)
        return 1

    os.makedirs(args.work, exist_ok=True)
    names = levels.level_names(rom)
    planets = levels.planet_names(rom)
    stages = {stage: levels.describe(rom, stage, names, planets)
              for stage in range(levels.OBJECT_TABLE_COUNT)}

    result = Result()
    jobs = []
    for stage in range(levels.OBJECT_TABLE_COUNT):
        document = stages[stage]
        directory = os.path.join(args.work, "jobs", "stage_%02d" % stage)
        os.makedirs(directory, exist_ok=True)
        jobs.append("level %x %d %s" % (stage, document["objects"]["size"],
                                        directory))
    pending = _pending_jobs(rom, stages, args.work)
    jobs += [line for line, _, _, _, _, _ in pending]
    if not run_jobs(args, jobs):
        print("FAIL: check-assets-levels runner failed")
        return 1

    for line, group, key, path, expected, stage in pending:
        try:
            produced = read_file(path)
        except OSError as error:
            result.add(group, key, False, str(error), stage)
            continue
        detail = first_difference(produced, expected)
        result.add(group, key, detail == "", detail, stage)
    _check_level_jobs(args, rom, stages, result)

    check_json_output(args, stages, result)

    movie_ok = False
    if not args.no_movie:
        movie_ok = movie_check(args.work, args.rom, stages[0], result)

    result.summary()
    if result.failures:
        for line in result.failures[:20]:
            print("mismatch: %s" % line)
        print("FAIL: check-assets-levels %d checks differ" % len(result.failures))
        return 1

    verified = result.verified_stages(levels.REACHABLE_STAGE_COUNT)
    print("levels: %d descriptions, %d reachable stages verified for objects, "
          "layout and tile data" % (levels.OBJECT_TABLE_COUNT, verified))
    if not movie_ok:
        print("FAIL: check-assets-levels movie in-situ check %s "
              "(levels=%d verified=%d)"
              % ("skipped by --no-movie" if args.no_movie else "did not run",
                 levels.OBJECT_TABLE_COUNT, verified))
        return 1
    print("movie: level 0 in-situ at frames %s ok"
          % ", ".join(map(str, STATE_FRAMES)))
    print("PASS: check-assets-levels levels=%d verified=%d movie=ok"
          % (levels.OBJECT_TABLE_COUNT, verified))
    return 0


def _pending_jobs(rom, stages, work):
    pending = []
    job_root = os.path.join(work, "jobs")
    for stage in range(levels.MAIN_PALETTE_COUNT):
        document = stages[stage]
        path = os.path.join(job_root, "palette_%02d.bin" % stage)
        pending.append(("palette %x %s" % (stage, path),
                        "stage palette", "palette_%02d" % stage, path,
                        bytes.fromhex("".join(document["palette"]["words"])),
                        stage))
    for stage in range(levels.REACHABLE_STAGE_COUNT):
        document = stages[stage]
        block_map = int(document["layout"]["block_map_source"], 16)
        path = os.path.join(job_root, "rowmap_%02d.bin" % stage)
        pending.append(("rowmap %x %s" % (block_map, path),
                        "stage block map", "rowmap_%02d" % stage, path,
                        maps.decode_rowrun(rom, block_map)[0], stage))
        definitions = int(document["layout"]["block_definition_source"], 16)
        path = os.path.join(job_root, "blocks_%02d.bin" % stage)
        pending.append(("decompress %x FF0000 %d %s" % (
            definitions, document["layout"]["block_definitions_bytes"], path),
            "stage block definitions", "blocks_%02d" % stage, path,
            decompress.decode(rom, "enigma", definitions)["data"], stage))
        for key in ("bytes", "words"):
            entry = int(document["tile_attributes"][key]["source"], 16)
            path = os.path.join(job_root, "attr_%s_%02d.bin" % (key, stage))
            pending.append(("decompress %x FF9000 %d %s" % (
                entry, document["tile_attributes"][key]["size"], path),
                "stage tile attribute %s" % key,
                "attr_%s_%02d" % (key, stage), path,
                decompress.decode(rom, "enigma", entry)["data"], stage))
    for stage in range(levels.MAIN_PALETTE_COUNT,
                       levels.REACHABLE_STAGE_COUNT):
        document = stages[stage]
        tiles = document["graphics"]["tiles"]
        source = int(tiles["source"], 16)
        path = os.path.join(job_root, "bonus_tiles_%02d.bin" % stage)
        pending.append(("decompress %x FF9000 %d %s" % (
            source, tiles["size"], path),
            "stage bonus tile graphics", "bonus_tiles_%02d" % stage, path,
            decompress.decode(rom, "enigma", source)["data"], stage))
    for stage in range(levels.MAIN_PALETTE_COUNT):
        document = stages[stage]
        background = int(document["graphics"]["background"]["source"], 16)
        path = os.path.join(job_root, "background_%02d.bin" % stage)
        pending.append(("tiles %x %s" % (background, path),
                        "stage background graphics", "background_%02d" % stage,
                        path, tile_stream(rom, background), stage))
        tiles = document["graphics"]["tiles"]
        source = int(tiles["source"], 16)
        path = os.path.join(job_root, "tiles_%02d.bin" % stage)
        if tiles["format"] == "enigma":
            pending.append(("decompress %x FF9000 %d %s" % (
                source, tiles["size"], path),
                "stage tile graphics", "tiles_%02d" % stage, path,
                decompress.decode(rom, "enigma", source)["data"], stage))
        else:
            pending.append(("tiles %x %s" % (source, path),
                            "stage tile graphics", "tiles_%02d" % stage,
                            path, tile_stream(rom, source), stage))
    return pending


def check_json_output(args, stages, result):
    for stage in range(levels.OBJECT_TABLE_COUNT):
        path = os.path.join(args.levels, "level_%02d.json" % stage)
        try:
            with open(path, encoding="utf-8") as handle:
                document = json.load(handle)
        except (OSError, ValueError) as error:
            result.add("json output", "level_%02d.json" % stage, False,
                       str(error), stage)
            continue
        expected = stages[stage]
        same = (
            document.get("stage") == stage
            and document["objects"]["source"] == expected["objects"]["source"]
            and document["objects"]["size"] == expected["objects"]["size"]
            and document["layout"]["block_map_source"]
            == expected["layout"]["block_map_source"]
            and document["layout"]["block_definition_source"]
            == expected["layout"]["block_definition_source"]
        )
        result.add("json output", "level_%02d.json" % stage, same,
                   "does not match the ROM tables", stage)
    path = os.path.join(args.levels, "manifest.json")
    result.add("json output", "manifest.json", os.path.isfile(path),
               "missing manifest")


def _check_level_jobs(args, rom, stages, result):
    job_root = os.path.join(args.work, "jobs")
    for stage in range(levels.OBJECT_TABLE_COUNT):
        document = stages[stage]
        directory = os.path.join(job_root, "stage_%02d" % stage)
        palette = bytes.fromhex("".join(document["object_palette"]["words"]))
        for group, key, path, expected in (
            ("stage object palette", "stage_%02d_palette" % stage,
             directory + "/palette.bin", palette + b"\x00" * 0x20),
            ("stage object list", "stage_%02d_objects" % stage,
             directory + "/objects.bin",
             decompress.decode(rom, "enigma",
                               int(document["objects"]["source"], 16))["data"]),
        ):
            try:
                produced = read_file(path)
            except OSError as error:
                result.add(group, key, False, str(error), stage)
                continue
            detail = first_difference(produced, expected)
            result.add(group, key, detail == "", detail, stage)
        state = bytearray()
        for word in document["objects"]["state_words"]:
            state += struct.pack(">H", int(word, 16)) + b"\x00\x00"
        path = directory + "/state.bin"
        try:
            produced = read_file(path)
        except OSError as error:
            result.add("stage object state", "stage_%02d_state" % stage,
                       False, str(error), stage)
            continue
        expected = bytes(state) + b"\x00" * (0x200 - len(state))
        detail = first_difference(produced, expected)
        result.add("stage object state", "stage_%02d_state" % stage,
                   detail == "", detail, stage)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
