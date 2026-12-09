#!/usr/bin/env python3
"""List Ristar's songs and sound effects by walking their sequence data.

    python3 tools/sound/list_songs.py --rom rom/ristar.md

The last line is machine readable:

    SUMMARY: songs=N effects=N unknown_commands=N [unknown=0x...,0x...]

Exit status is 0 when every stream was walked, 1 when a stream contains an
unknown command or an invalid branch.  Unknown bytes are always reported with
their address; they are never skipped.
"""

import argparse
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from sound_data import Rom, SoundData, PCM, FM, PSG  # noqa: E402


def _instrument_text(table):
    if not table:
        return "-"
    return ",".join(str(key) for key in sorted(table))


def _kind_text(kind):
    return {PCM: "pcm", FM: "fm", PSG: "psg"}[kind]


def _write_song(index, song):
    print("song %02d %06X tempo=0x%02X multiplier=%d channels=%d "
          "ticks=%d instruments=%s"
          % (index, song.address, song.tempo, song.multiplier,
             len(song.channels), song.ticks,
             _instrument_text(song.instruments)))
    for channel in song.channels:
        sequence = channel.sequence
        print("  ch %d %-3s spec=0x%02X %06X ticks=%d commands=%d "
              "notes=%d rests=%d instruments=%s samples=%s end=%s"
              % (channel.index, _kind_text(channel.kind), channel.spec,
                 channel.address, sequence.ticks, sequence.commands,
                 sequence.notes, sequence.rests,
                 _instrument_text(sequence.instruments),
                 _instrument_text(sequence.samples), sequence.end))


def _write_effect(index, effect):
    print("effect %3d command=0x%02X %06X channels=%d ticks=%d "
          "instruments=%s"
          % (index, effect.command, effect.address, len(effect.channels),
             effect.ticks, _instrument_text(effect.instruments)))
    for channel in effect.channels:
        sequence = channel.sequence
        print("  ch %d %-3s spec=0x%02X %06X ticks=%d commands=%d "
              "notes=%d rests=%d instruments=%s samples=%s end=%s"
              % (channel.index, _kind_text(channel.kind), channel.spec,
                 channel.address, sequence.ticks, sequence.commands,
                 sequence.notes, sequence.rests,
                 _instrument_text(sequence.instruments),
                 _instrument_text(sequence.samples), sequence.end))


def _write_tables(data):
    print("pcm note table %06X entries=%d"
          % (data.layout.pcm_note_table, data.layout.pcm_note_count))
    for note in data.pcm_notes():
        print("  note %3d byte=0x%02X priority=0x%02X %s descriptor=%d"
              % (note.index, note.byte, note.priority, note.mode,
                 note.descriptor))
    print("pcm command table %06X entries=%d"
          % (data.layout.pcm_command_table, data.layout.pcm_command_count))
    for command in data.pcm_commands():
        print("  cmd 0x%02X byte=0x%02X priority=0x%02X %s descriptor=%d"
              % (command.command, command.byte, command.priority,
                 command.mode, command.descriptor))
    samples = data.samples()
    total = sum(sample.length for sample in samples)
    print("sample descriptors %06X entries=%d bytes=%d"
          % (data.layout.sample_table, len(samples), total))
    for sample in samples:
        print("  sample %2d %06X length=%d bank=0x%02X pointer=0x%04X "
              "first=%d remaining=%d"
              % (sample.index, sample.address, sample.length, sample.bank,
                 sample.pointer, sample.first_block, sample.remaining))


def main(argv):
    parser = argparse.ArgumentParser(
        prog="list_songs.py",
        description="walk the Ristar 68000 sound module's songs and effects")
    parser.add_argument("--rom", default="rom/ristar.md")
    parser.add_argument("--region", type=int, choices=(0, 1), default=1,
                        help="value of the 0xFF07 region flag (default 1)")
    parser.add_argument("--tables", action="store_true",
                        help="also print the PCM note, command and sample "
                             "tables")
    args = parser.parse_args(argv)

    try:
        rom = Rom.from_file(args.rom)
    except OSError as error:
        print("FAIL: list-songs cannot read %s: %s" % (args.rom, error))
        return 2

    data = SoundData(rom)
    songs = data.songs(args.region)
    effects = data.effects(args.region)

    print("# Ristar 68000 sound module: 34 songs at 0x%06X, "
          "121 effects at 0x%06X" % (data.layout.song_table,
                                     data.layout.effect_table))
    for index, song in enumerate(songs, 1):
        _write_song(index, song)
    for index, effect in enumerate(effects, 1):
        _write_effect(index, effect)
    if args.tables:
        _write_tables(data)

    unknown = []
    for index, song in enumerate(songs, 1):
        for channel in song.channels:
            unknown.extend(channel.sequence.unknown)
    for index, effect in enumerate(effects, 1):
        for channel in effect.channels:
            unknown.extend(channel.sequence.unknown)
    for item in unknown:
        print("UNKNOWN: %s" % item.text())

    addresses = ",".join("0x%06X" % item.address for item in unknown)
    print("SUMMARY: songs=%d effects=%d unknown_commands=%d%s"
          % (len(songs), len(effects), len(unknown),
             (" unknown=" + addresses) if addresses else ""))
    return 1 if unknown else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
