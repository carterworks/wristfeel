#!/usr/bin/env python3
"""Mechanical checks for the extracted object animations and mapping tables.

Every fact is re-derived from the ROM and from the two text outputs; no ROM
data is embedded here.  The check proves the table pointers, the record
bounds, the stored counts, the piece sizes, the dispatch table targets and the
rendered pictures, then compares the two text outputs with their recorded
SHA-256 values.
"""

import argparse
import hashlib
import json
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                "..", "..", "tools", "assets"))

import objects
import png

DISPATCH_TABLE = 0x003B84
DISPATCH_ENTRIES = 448


class CheckError(Exception):
    pass


def require(condition, message):
    if not condition:
        raise CheckError(message)


def parse_pairs(path):
    rows = []
    for line in open(path):
        line = line.strip()
        if not line or line.startswith('#'):
            continue
        fields = {}
        for item in line.split():
            key, sep, value = item.partition('=')
            require(key, "%s: malformed field: %s" % (path, line))
            fields[key] = value if sep else True
        rows.append(fields)
    return rows


def check_dispatch(rom):
    end = DISPATCH_TABLE + 4 * DISPATCH_ENTRIES
    require(end <= len(rom), "dispatch table runs past the ROM")
    noop = 0
    for index in range(DISPATCH_ENTRIES):
        target = struct.unpack_from(">I", rom, DISPATCH_TABLE + 4 * index)[0]
        require(target < len(rom),
                "dispatch entry %d -> %08X is outside the ROM" % (index, target))
        require(target % 2 == 0, "dispatch entry %d -> %08X is odd" % (index, target))
        if target == 0x000528:
            noop += 1
    return noop


def check_animations(rom, anim_rows):
    tables = 0
    scripts = 0
    current = None
    expected_entries = 0
    seen = 0
    for row in anim_rows:
        if "table" in row:
            if current is not None:
                require(seen == expected_entries,
                        "table %s has %d scripts, expected %d"
                        % (current, seen, expected_entries))
            current = row["table"]
            expected_entries = int(row["entries"])
            require(expected_entries >= 1, "table %s has no entries" % current)
            require(row["count_from"] in ("code", "size"),
                    "table %s has count_from=%s" % (current, row["count_from"]))
            base = int(current, 16)
            require(base + 2 * expected_entries <= len(rom),
                    "table %s runs past the ROM" % current)
            tables += 1
            seen = 0
        else:
            require(current is not None, "script line before any table line")
            require(row["script"].startswith(current + ":"),
                    "script %s does not belong to table %s" % (row["script"], current))
            index = int(row["script"].split(":")[1], 16)
            require(index == seen, "script %s is out of order" % row["script"])
            base = int(current, 16)
            offset = objects.read_signed_word(rom, base + 2 * index)
            require((offset & 0xFFFF) == int(row["offset"], 16),
                    "script %s offset does not match the ROM" % row["script"])
            target = base + offset
            require(0 <= target < len(rom),
                    "script %s target is outside the ROM" % row["script"])
            count = rom[target]
            duration = rom[target + 1]
            require(count == int(row["count"]),
                    "script %s count %d, ROM %d" % (row["script"], int(row["count"]), count))
            require(duration == int(row["duration"]),
                    "script %s duration does not match the ROM" % row["script"])
            require(target + 2 + count <= len(rom),
                    "script %s runs past the ROM" % row["script"])
            ids = row["ids"]
            values = [] if ids == "-" else [int(value, 16) for value in ids.split(",")]
            require(len(values) == count,
                    "script %s stores %d frame ids, count is %d"
                    % (row["script"], len(values), count))
            require(values == list(rom[target + 2:target + 2 + count]),
                    "script %s frame ids do not match the ROM" % row["script"])
            seen += 1
            scripts += 1
    require(current is not None, "no animation table found")
    require(seen == expected_entries,
            "table %s has %d scripts, expected %d" % (current, seen, expected_entries))
    return tables, scripts


def check_mappings(rom, map_rows):
    tables = 0
    frames = 0
    pieces = 0
    current = None
    expected_frames = 0
    seen = 0
    for row in map_rows:
        if "table" in row:
            if current is not None:
                require(seen == expected_frames,
                        "table %s has %d frames, expected %d"
                        % (current, seen, expected_frames))
            current = row["table"]
            base = int(current, 16)
            require(base < len(rom), "table %s is outside the ROM" % current)
            expected_frames = int(row["frames"])
            require(expected_frames >= 1, "table %s has no frames" % current)
            require(row["stop"].startswith(("frame", "limit")),
                    "table %s stop reason %s" % (current, row["stop"]))
            tables += 1
            seen = 0
        elif "frame" in row:
            require(current is not None, "frame line before any table line")
            require(row["frame"].startswith(current + ":"),
                    "frame %s does not belong to table %s" % (row["frame"], current))
            index = int(row["frame"].split(":")[1], 16)
            require(index == seen, "frame %s is out of order" % row["frame"])
            base = int(current, 16)
            offset = objects.read_signed_word(rom, base + 2 * index)
            target = base + offset
            require(0 <= target < len(rom),
                    "frame %s points outside the ROM" % row["frame"])
            count = rom[target]
            if "empty" in row:
                require(count & 0x80, "frame %s is not an empty record" % row["frame"])
                require(int(row["count"]) == 0,
                        "frame %s empty count is not zero" % row["frame"])
                frames += 1
            else:
                stored = int(row["count"])
                require(not (count & 0x80),
                        "frame %s is an empty record in the ROM" % row["frame"])
                require(stored == count + 1,
                        "frame %s has %d pieces, stored count+1 is %d"
                        % (row["frame"], stored, count + 1))
                require(target + 2 + 6 * stored <= len(rom),
                        "frame %s runs past the ROM" % row["frame"])
                frames += 1
            seen += 1
        else:
            require(current is not None, "piece line before any frame line")
            frame_key = row["piece"].rsplit(":", 1)[0]
            require(row["piece"].startswith(current + ":"),
                    "piece %s does not belong to table %s" % (row["piece"], current))
            number = int(row["piece"].rsplit(":", 1)[1])
            frame = int(frame_key.split(":")[1], 16)
            base = int(current, 16)
            offset = objects.read_signed_word(rom, base + 2 * frame)
            target = base + offset
            at = target + 2 + 6 * number
            require(at + 6 <= len(rom), "piece %s runs past the ROM" % row["piece"])
            require(objects._signed_byte(rom[at]) == int(row["dy"]),
                    "piece %s dy does not match the ROM" % row["piece"])
            size = rom[at + 1]
            require(size == int(row["size"], 16),
                    "piece %s size does not match the ROM" % row["piece"])
            require(size <= 0x0F,
                    "piece %s has illegal size %02X" % (row["piece"], size))
            width = ((size >> 2) & 3) + 1
            height = (size & 3) + 1
            require(row["tiles"] == "%dx%d" % (width, height),
                    "piece %s tile count does not match its size" % row["piece"])
            attr = objects.read_word(rom, at + 2)
            require(attr == int(row["attr"], 16),
                    "piece %s attr does not match the ROM" % row["piece"])
            require(attr < 0x1000,
                    "piece %s attr %04X is not a tile offset plus h flip"
                    % (row["piece"], attr))
            require(rom[at + 4] == int(row["flip"], 16),
                    "piece %s flip byte does not match the ROM" % row["piece"])
            require(objects._signed_byte(rom[at + 5]) == int(row["dx2"]),
                    "piece %s dx2 does not match the ROM" % row["piece"])
            pieces += 1
    require(current is not None, "no mapping table found")
    require(seen == expected_frames,
            "table %s has %d frames, expected %d" % (current, seen, expected_frames))
    return tables, frames, pieces


def check_pictures(out_dir, index, expected_rendered):
    rendered = index["frames"]
    require(len(rendered) == expected_rendered,
            "index lists %d pictures, expected %d" % (len(rendered), expected_rendered))
    require(expected_rendered >= 20,
            "only %d pictures rendered, at least 20 are required" % expected_rendered)
    on_disk = sorted(name for name in os.listdir(out_dir)
                     if name.startswith("frame_") and name.endswith(".png"))
    require(len(on_disk) == len(rendered),
            "%d picture files on disk, %d in the index" % (len(on_disk), len(rendered)))
    for item in rendered:
        path = os.path.join(out_dir, item["file"])
        require(os.path.exists(path), "picture %s is missing" % item["file"])
        require(item["tiled_pieces"] + item["rectangle_pieces"] == item["pieces"],
                "picture %s draws %d pieces but records %d pieces"
                % (item["file"], item["tiled_pieces"] + item["rectangle_pieces"],
                   item["pieces"]))
        require(item["pieces"] >= 1, "picture %s has no pieces" % item["file"])
        width, height, rows = png.read_rgb(path)
        require(width == item["width"] and height == item["height"],
                "picture %s is %dx%d, index says %dx%d"
                % (item["file"], width, height, item["width"], item["height"]))
        require(len(rows) == height, "picture %s has %d rows" % (item["file"], len(rows)))
        require(len(rows[0]) == width * 3, "picture %s has a bad row size" % item["file"])
    expected_names = sorted(item["file"] for item in rendered)
    require(on_disk == expected_names,
            "picture files on disk do not match the index list")
    return len(rendered)


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--rom", default="rom/ristar.md")
    parser.add_argument("--objects", default="build/assets/objects")
    parser.add_argument("--expected", default="tests/assets_objects/expected.json")
    args = parser.parse_args(argv)
    try:
        rom = open(args.rom, "rb").read()
        expected = json.load(open(args.expected))
        anim_path = os.path.join(args.objects, "animations.txt")
        map_path = os.path.join(args.objects, "mappings.txt")
        index = json.load(open(os.path.join(args.objects, "index.json")))
        anim_text = open(anim_path, "rb").read()
        map_text = open(map_path, "rb").read()

        noop = check_dispatch(rom)
        anim_tables, anim_scripts = check_animations(
            rom, parse_pairs(anim_path))
        map_tables, map_frames, map_pieces = check_mappings(
            rom, parse_pairs(map_path))
        rendered = check_pictures(args.objects, index, expected["rendered"])

        require(index["animation_tables"] == len(objects.ANIMATION_TABLES),
                "index says %d animation tables, the tool lists %d"
                % (index["animation_tables"], len(objects.ANIMATION_TABLES)))
        require(index["mapping_tables"] == len(objects.MAPPING_TABLES),
                "index says %d mapping tables, the tool lists %d"
                % (index["mapping_tables"], len(objects.MAPPING_TABLES)))
        require(index["animation_scripts"] == anim_scripts,
                "index says %d scripts, the text has %d"
                % (index["animation_scripts"], anim_scripts))
        require(index["mapping_frames"] == map_frames,
                "index says %d frames, the text has %d"
                % (index["mapping_frames"], map_frames))
        require(index["mapping_pieces"] == map_pieces,
                "index says %d pieces, the text has %d"
                % (index["mapping_pieces"], map_pieces))
        require(len(objects.ANIMATION_TABLES) == expected["animation_tables"],
                "table list has %d animation tables, expected %d"
                % (len(objects.ANIMATION_TABLES), expected["animation_tables"]))
        require(len(objects.MAPPING_TABLES) == expected["mapping_tables"],
                "table list has %d mapping tables, expected %d"
                % (len(objects.MAPPING_TABLES), expected["mapping_tables"]))
        require(anim_tables == expected["animation_tables"],
                "%d animation tables decoded, expected %d"
                % (anim_tables, expected["animation_tables"]))
        require(map_tables == expected["mapping_tables"],
                "%d mapping tables decoded, expected %d"
                % (map_tables, expected["mapping_tables"]))
        require(anim_scripts == expected["animation_scripts"],
                "%d animation scripts decoded, expected %d"
                % (anim_scripts, expected["animation_scripts"]))
        require(map_frames == expected["mapping_frames"],
                "%d mapping frames decoded, expected %d"
                % (map_frames, expected["mapping_frames"]))
        require(map_pieces == expected["mapping_pieces"],
                "%d pieces decoded, expected %d"
                % (map_pieces, expected["mapping_pieces"]))

        digest = hashlib.sha256(anim_text).hexdigest()
        require(digest == expected["sha256"]["animations.txt"],
                "animations.txt sha256 %s, expected %s"
                % (digest, expected["sha256"]["animations.txt"]))
        digest = hashlib.sha256(map_text).hexdigest()
        require(digest == expected["sha256"]["mappings.txt"],
                "mappings.txt sha256 %s, expected %s"
                % (digest, expected["sha256"]["mappings.txt"]))
        require(index["sha256"]["animations.txt"] == expected["sha256"]["animations.txt"],
                "index.json animation hash disagrees with the expected value")
        require(index["sha256"]["mappings.txt"] == expected["sha256"]["mappings.txt"],
                "index.json mapping hash disagrees with the expected value")
    except (CheckError, objects.ObjectError, png.PngError) as error:
        print("FAIL: check-assets-objects %s" % error)
        return 1
    except OSError as error:
        print("FAIL: check-assets-objects %s" % error)
        return 1
    print("dispatch entries=%d no_op=%d" % (DISPATCH_ENTRIES, noop))
    print("animations tables=%d scripts=%d" % (anim_tables, anim_scripts))
    print("mappings tables=%d frames=%d pieces=%d"
          % (map_tables, map_frames, map_pieces))
    print("pictures=%d" % rendered)
    print("PASS: check-assets-objects animations=%d mappings=%d frames=%d rendered=%d"
          % (anim_scripts, map_tables, map_frames, rendered))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
