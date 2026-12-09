#!/usr/bin/env python3
"""Check the extracted Ristar palettes and tile sheets against the game.

Three independent claims are tested:

1. tiles.  For six blobs loaded during ``movies/level1.txt`` and three during
   ``movies/idle.txt`` the decoded tile bytes equal the bytes in the game's
   video memory at the load address, in the state dump the frame after the
   load.  The blobs and frames are listed in ``build/assets/tiles/manifest.json``.
2. palettes.  On six frames (one idle, five level-1) every one of the four
   CRAM rows equals a 16-colour palette written by
   ``tools/assets/palettes.py``.  The match is by Mega Drive colour word, and
   the check names the file for each row.
3. pictures.  Every PNG written by the tools is decoded by
   ``tools/assets/png.py``; the tile sheets are checked against the blob and
   palette they were made from, and the swatch sheet against its palette list.

The binary is a private copy under ``build/assets/bin2`` because other workers
rebuild ``build/ristar-headless`` while checks run.
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools", "assets"))

import decompress
import png
import tiles

STATE_VRAM = 0x10000
STATE_CRAM = 0x20000
STATE_SIZE = 0x20130


class CheckError(Exception):
    pass


def copy_binary(source, target):
    os.makedirs(os.path.dirname(target), exist_ok=True)
    if not os.path.exists(target):
        shutil.copy2(source, target)
    with open(target, "rb") as handle:
        digest = hashlib.sha256(handle.read()).hexdigest()
    return digest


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
        [binary, "--rom", rom, "--movie", movie_path,
         "--frames", str(frame + 1), "--state-every", str(frame),
         "--out", directory],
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


def verify_tiles(rom, rom_path, binary, movies, work, manifest):
    blobs = {int(blob["address"], 16): blob for blob in manifest["blobs"]}
    data = {}
    for entry in manifest["verification"]:
        address = int(entry["address"], 16)
        if address not in blobs:
            raise CheckError("verification refers to unknown blob %06X" % address)
        if address not in data:
            data[address] = decompress.decompress_enigma(rom, address)[0]
    results = []
    for entry in manifest["verification"]:
        address = int(entry["address"], 16)
        blob = data[address]
        length = entry["bytes"]
        if length <= 0 or length > len(blob):
            raise CheckError("%06X: bad verified length %d" % (address, length))
        path = state_path(binary, rom_path, movies, work,
                          entry["movie"], entry["frame"])
        state = load_state(path)
        vram = state[STATE_VRAM:STATE_VRAM + 0x10000]
        start = int(entry["vram"], 16)
        if start + length > len(vram):
            raise CheckError("%06X: VRAM range runs past 64 KiB" % address)
        region = vram[start:start + length]
        if region != blob[:length]:
            first = next(
                (index for index, pair in enumerate(zip(region, blob))
                 if pair[0] != pair[1]),
                min(len(region), len(blob)),
            )
            raise CheckError(
                "%06X %s frame %d: VRAM %04X differs at %d"
                % (address, entry["movie"], entry["frame"], start, first))
        decoded_blob = tiles.decode_blob(blob[:length])
        decoded_vram = tiles.decode_blob(region)
        if decoded_blob != decoded_vram:
            raise CheckError("%06X: decoded tiles differ from VRAM" % address)
        results.append({
            "address": address,
            "movie": entry["movie"],
            "frame": entry["frame"],
            "vram": start,
            "bytes": length,
            "full": length == len(blob),
        })
        print("tiles %-7s frame=%-4d %06X -> vram=%04X bytes=%d/%d %s"
              % (entry["movie"], entry["frame"], address, start, length,
                 len(blob), "full" if length == len(blob) else "loaded part"))
    level1 = sum(1 for item in results if item["movie"] == "level1")
    idle = sum(1 for item in results if item["movie"] == "idle")
    if level1 < 6:
        raise CheckError("only %d level1 blobs verified, need 6" % level1)
    if idle < 3:
        raise CheckError("only %d idle blobs verified, need 3" % idle)
    return results


def load_palette_index(out_dir):
    path = os.path.join(out_dir, "index.json")
    with open(path, "r", encoding="utf-8") as handle:
        index = json.load(handle)
    lookup = {}
    for entry in index["entries"]:
        with open(os.path.join(out_dir, entry["file"]), "r",
                  encoding="utf-8") as handle:
            document = json.load(handle)
        key = tuple(int(word, 16) for word in document["md_colors"])
        lookup.setdefault(key, []).append({
            "file": entry["file"],
            "address": document["address"],
            "name": document["name"],
        })
    return index, lookup


def verify_palettes(binary, rom_path, movies, work, out_dir):
    index, lookup = load_palette_index(out_dir)
    frames = [("idle", 500), ("level1", 860), ("level1", 880),
              ("level1", 920), ("level1", 940), ("level1", 960)]
    verified = 0
    for movie, frame in frames:
        path = state_path(binary, rom_path, movies, work, movie, frame)
        state = load_state(path)
        cram = state[STATE_CRAM:STATE_CRAM + 128]
        rows = []
        for row in range(4):
            words = tuple(
                (cram[row * 32 + 2 * index] << 8)
                | cram[row * 32 + 2 * index + 1]
                for index in range(16)
            )
            matches = lookup.get(words)
            if not matches:
                raise CheckError(
                    "%s frame %d CRAM row %d is not an extracted palette"
                    % (movie, frame, row))
            match = matches[0]
            rows.append(match)
        verified += 1
        print("palette %-7s frame=%-4d %s" % (
            movie, frame,
            " ".join("%d:%s(%s)" % (row, item["address"], item["file"])
                     for row, item in enumerate(rows))))
    if verified < 4:
        raise CheckError("only %d palette frames verified, need 4" % verified)
    return index, verified


def verify_pngs(rom, out_palettes, out_tiles, manifest, palette_index):
    checked = 0
    width, height, rows = png.read_rgb(
        os.path.join(out_palettes, "swatches.png"))
    expected_height = palette_index["count"] * (32 + 4)
    if width != 16 * 32 or height != expected_height:
        raise CheckError("swatches.png is %dx%d" % (width, height))
    for position, entry in enumerate(palette_index["entries"]):
        with open(os.path.join(out_palettes, entry["file"]), "r",
                  encoding="utf-8") as handle:
            document = json.load(handle)
        top = position * (32 + 4)
        for column, colour in enumerate(document["colors"]):
            pixel = rows[top + 16][column * 32 * 3:column * 32 * 3 + 3]
            if list(pixel) != list(colour):
                raise CheckError(
                    "swatches.png row %d column %d is %s, expected %s"
                    % (position, column, pixel.hex(), colour))
    checked += 1

    for blob in manifest["blobs"]:
        path = os.path.join(out_tiles, blob["sheet"])
        width, height, rows = png.read_rgb(path)
        count = blob["tiles"]
        page_rows = (count + tiles.TILES_PER_ROW - 1) // tiles.TILES_PER_ROW
        cell = tiles.TILE_WIDTH * 2
        gap = 1
        expected_width = tiles.TILES_PER_ROW * (cell + gap) + gap
        expected_height = page_rows * (cell + gap) + gap
        if width != expected_width or height != expected_height:
            raise CheckError("%s: tile sheet is %dx%d, expected %dx%d"
                             % (path, width, height,
                                expected_width, expected_height))
        address = int(blob["address"], 16)
        data = decompress.decompress_enigma(rom, address)[0]
        first_tile = tiles.decode_tile(data, 0)
        if blob["palette"]["kind"] == "rom":
            palette = tiles.rom_palette(
                rom, int(blob["palette"]["address"], 16))
        else:
            palette = tiles.grey_ramp()
        for y in range(tiles.TILE_HEIGHT):
            for x in range(tiles.TILE_WIDTH):
                colour = palette[first_tile[y][x]]
                pixel = rows[gap + y * 2][(gap + x * 2) * 3:
                                          (gap + x * 2) * 3 + 3]
                if bytes(pixel) != bytes(colour):
                    raise CheckError(
                        "%s: first tile pixel %d,%d is %s, expected %s"
                        % (path, x, y, pixel.hex(), colour.hex()))
        checked += 1
    return checked


def main(argv):
    parser = argparse.ArgumentParser(description="verify the graphics extractors")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--movies", required=True)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--binary-copy", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--palettes", required=True)
    parser.add_argument("--tiles", required=True)
    args = parser.parse_args(argv)

    if not os.path.exists(args.binary) and not os.path.exists(args.binary_copy):
        print("FAIL: check-assets-gfx missing %s (run ./dev build)" % args.binary)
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
        with open(os.path.join(args.tiles, "manifest.json"), "r",
                  encoding="utf-8") as handle:
            manifest = json.load(handle)
        tile_results = verify_tiles(
            rom, args.rom, args.binary_copy, args.movies, args.work, manifest)
        palette_index, palette_frames = verify_palettes(
            args.binary_copy, args.rom, args.movies, args.work, args.palettes)
        pictures = verify_pngs(
            rom, args.palettes, args.tiles, manifest, palette_index)
    except (CheckError, OSError, KeyError, ValueError,
            decompress.AssetError, png.PngError) as error:
        print("FAIL: check-assets-gfx %s" % error)
        return 1

    print("pngs=%d palette_frames=%d" % (pictures, palette_frames))
    print("PASS: check-assets-gfx tiles_blobs=%d palettes=%d verified_blobs=%d"
          % (len(manifest["blobs"]), palette_index["count"],
             len(tile_results)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
