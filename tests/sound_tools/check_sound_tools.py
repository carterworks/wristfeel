#!/usr/bin/env python3
"""Check the 68000 sound-module reader: synthetic unit tests, then the ROM.

    python3 tests/sound_tools/check_sound_tools.py --rom rom/ristar.md

The last line is either

    PASS: check-sound-tools songs=N effects=N unknown_commands=0

or a FAIL line carrying the unknown count and the addresses that produced it.
"""

import argparse
import importlib.util
import os
import subprocess
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools", "sound"))

from sound_data import Rom, SoundData  # noqa: E402

TEST_PATH = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                         "test_sound_data.py")


def load_tests():
    spec = importlib.util.spec_from_file_location("test_sound_data", TEST_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return unittest.defaultTestLoader.loadTestsFromModule(module)


def run_unit_tests():
    suite = load_tests()
    result = unittest.TextTestRunner(verbosity=1).run(suite)
    return result.wasSuccessful(), result


def walk_rom(rom_path):
    rom = Rom.from_file(rom_path)
    data = SoundData(rom)
    songs = data.songs()
    effects = data.effects()
    unknown = []
    for song in songs:
        for channel in song.channels:
            for item in channel.sequence.unknown:
                item.channel = item.channel or (
                    "song %d channel %d" % (song.index, channel.index))
                unknown.append(item)
    for effect in effects:
        for channel in effect.channels:
            for item in channel.sequence.unknown:
                item.channel = item.channel or (
                    "effect 0x%02X channel %d" % (effect.command,
                                                  channel.index))
                unknown.append(item)
    return songs, effects, unknown


def run_cli(rom_path):
    script = os.path.join(ROOT, "tools", "sound", "list_songs.py")
    completed = subprocess.run(
        [sys.executable, script, "--rom", rom_path],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    output_dir = os.path.join(ROOT, "build", "sound")
    os.makedirs(output_dir, exist_ok=True)
    with open(os.path.join(output_dir, "list_songs.txt"), "w",
              encoding="utf-8", newline="\n") as handle:
        handle.write(completed.stdout)
    if completed.stderr:
        with open(os.path.join(output_dir, "list_songs.err"), "w",
                  encoding="utf-8", newline="\n") as handle:
            handle.write(completed.stderr)
    summary = ""
    for line in completed.stdout.splitlines():
        if line.startswith("SUMMARY: "):
            summary = line[len("SUMMARY: "):]
    return completed.returncode, summary, completed.stdout, completed.stderr


def main(argv):
    parser = argparse.ArgumentParser(
        prog="check_sound_tools.py",
        description="check the Ristar 68000 sound-module reader")
    parser.add_argument("--rom", default=os.path.join(ROOT, "rom", "ristar.md"))
    args = parser.parse_args(argv)

    if not os.path.exists(args.rom):
        print("FAIL: check-sound-tools missing ROM %s" % args.rom)
        return 1

    try:
        passed, result = run_unit_tests()
    except Exception as error:
        print("FAIL: check-sound-tools unit tests raised %s: %s"
              % (type(error).__name__, error))
        return 1
    if not passed:
        print("FAIL: check-sound-tools %d of %d unit tests failed"
              % (len(result.failures) + len(result.errors),
                 result.testsRun))
        return 1

    try:
        songs, effects, unknown = walk_rom(args.rom)
    except Exception as error:
        print("FAIL: check-sound-tools walk raised %s: %s"
              % (type(error).__name__, error))
        return 1

    code, summary, stdout, stderr = run_cli(args.rom)
    if code != 0 or not summary.startswith(
            "songs=%d effects=%d unknown_commands=" % (len(songs),
                                                        len(effects))):
        addresses = ",".join("0x%06X" % item.address for item in unknown)
        print("FAIL: check-sound-tools songs=%d effects=%d unknown_commands=%d"
              " at %s" % (len(songs), len(effects), len(unknown),
                          addresses or "none"))
        if stderr:
            print(stderr.rstrip())
        return 1

    if unknown:
        addresses = ",".join("0x%06X" % item.address for item in unknown)
        for item in unknown:
            print("UNKNOWN: %s" % item.text())
        print("FAIL: check-sound-tools songs=%d effects=%d unknown_commands=%d"
              " at %s" % (len(songs), len(effects), len(unknown), addresses))
        return 1

    print("songs=%d effects=%d unknown_commands=0" % (len(songs),
                                                      len(effects)))
    print("PASS: check-sound-tools songs=%d effects=%d unknown_commands=0"
          % (len(songs), len(effects)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
