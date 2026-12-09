#!/usr/bin/env python3
"""Build an input movie from a short, readable script.

    python3 tools/make_movie.py movies/round1_long.script.txt

A script declares its length in a comment and then gives segments:

    # frames: 6000
    # Round 1: start the game, then run right and jump.
    frames 600-1700 hold Right
    frames 900-1700 press B every 45
    frame 1500 press Start
    frames 2500-4000 random seed 12345

Actions set button bits; bits from overlapping segments are added together.
`hold` sets the bits for every frame of the range, `press` sets them on one
frame (or every N frames), and `random` replaces the whole pad state for
frames of its range every RANDOM_PERIOD frames with a seeded choice that never
presses Start, so the game is not left paused.
Buttons: Up, Down, Left, Right, A, B, C, Start, none; several may be joined
with '+' (for example Right+A).
"""

import argparse
import re
import sys
from pathlib import Path

BUTTONS = {
    "up": 0x01,
    "down": 0x02,
    "left": 0x04,
    "right": 0x08,
    "a": 0x10,
    "b": 0x20,
    "c": 0x40,
    "start": 0x80,
}
LETTERS = "UDLRABCS"
RANDOM_PERIOD = 15
RANDOM_IDLE_ODDS = 3


class ScriptError(Exception):
    pass


def button_bits(text):
    bits = 0
    for name in text.split("+"):
        key = name.strip().lower()
        if key in ("", "none"):
            continue
        if key not in BUTTONS:
            raise ScriptError("unknown button %r" % name)
        bits |= BUTTONS[key]
    return bits


def letter_string(bits):
    letters = "".join(letter for letter, bit in zip(LETTERS, (0x01, 0x02, 0x04, 0x08,
                                                             0x10, 0x20, 0x40, 0x80))
                      if bits & bit)
    return letters or "."


class Random:
    def __init__(self, seed):
        self.state = seed & 0xFFFFFFFF

    def next(self):
        self.state = (self.state * 1664525 + 1013904223) & 0xFFFFFFFF
        return self.state >> 8

    def pad(self):
        value = self.next()
        if value % 10 < RANDOM_IDLE_ODDS:
            return 0
        direction = (value >> 4) % 9
        bits = {
            0: 0, 1: 0x01, 2: 0x01 | 0x08, 3: 0x02, 4: 0x04, 5: 0x08,
            6: 0x08 | 0x01, 7: 0x08 | 0x02, 8: 0x04,
        }[direction]
        action = (value >> 12) % 7
        bits |= {0: 0, 1: 0x10, 2: 0x20, 3: 0x40, 4: 0x10 | 0x20,
                 5: 0x20 | 0x40, 6: 0x10 | 0x40}[action]
        if value % 7 == 0:
            bits |= 0x10 if (value >> 16) % 2 else 0x40
        return bits


def frame_range(fields, path, number):
    if len(fields) < 2 or "-" not in fields[1]:
        raise ScriptError("%s:%d: expected a frame range A-B" % (path, number))
    try:
        start, end = (int(value) for value in fields[1].split("-", 1))
    except ValueError:
        raise ScriptError("%s:%d: invalid frame range %r" % (path, number, fields[1]))
    if start < 0 or end < start:
        raise ScriptError("%s:%d: invalid frame range %r" % (path, number, fields[1]))
    return start, end


def parse(path):
    text = path.read_text(encoding="utf-8")
    length = None
    pads = {}
    directives = 0
    description = []
    for number, raw in enumerate(text.splitlines(), 1):
        line = raw.split("#", 1)[0].strip()
        comment = raw.split("#", 1)[1].strip() if "#" in raw else ""
        if comment.lower().startswith("frames:"):
            try:
                length = int(comment.split(":", 1)[1])
            except ValueError:
                raise ScriptError("%s:%d: invalid length" % (path, number))
            continue
        if not line:
            if comment:
                description.append(comment)
            continue
        fields = line.split()
        directives += 1
        if fields[0] == "frame":
            if len(fields) < 4 or fields[2] != "press":
                raise ScriptError("%s:%d: expected frame N press BUTTONS" % (path, number))
            end = int(fields[1])
            start = end
            bits = button_bits("".join(fields[3:]))
            pads.setdefault(start, 0)
            for frame in range(start, end + 1):
                pads[frame] = pads.get(frame, 0) | bits
        elif fields[0] == "frames":
            start, end = frame_range(fields, path, number)
            if len(fields) < 4:
                raise ScriptError("%s:%d: missing action" % (path, number))
            action = fields[2]
            if action == "random":
                if len(fields) != 5 or fields[3] != "seed":
                    raise ScriptError("%s:%d: expected random seed N" % (path, number))
                try:
                    seed = int(fields[4])
                except ValueError:
                    raise ScriptError("%s:%d: invalid seed" % (path, number))
                generator = Random(seed)
                for frame in range(start, end + 1, RANDOM_PERIOD):
                    bits = generator.pad()
                    for offset in range(RANDOM_PERIOD):
                        if frame + offset <= end:
                            pads[frame + offset] = bits
            elif action == "hold":
                bits = button_bits("".join(fields[3:]))
                for frame in range(start, end + 1):
                    pads[frame] = pads.get(frame, 0) | bits
            elif action == "press":
                if len(fields) < 6 or fields[4] != "every":
                    raise ScriptError("%s:%d: expected press BUTTONS every N" % (path, number))
                try:
                    every = int(fields[5])
                except ValueError:
                    raise ScriptError("%s:%d: invalid period" % (path, number))
                if every <= 0:
                    raise ScriptError("%s:%d: period must be positive" % (path, number))
                bits = button_bits("".join(fields[3:4]))
                for frame in range(start, end + 1, every):
                    pads[frame] = pads.get(frame, 0) | bits
            else:
                raise ScriptError("%s:%d: unknown action %r" % (path, number, action))
        else:
            raise ScriptError("%s:%d: unknown directive %r" % (path, number, fields[0]))
    if length is None:
        raise ScriptError("%s: missing '# frames: N' line" % path)
    if directives == 0:
        raise ScriptError("%s: no directives" % path)
    for frame in pads:
        if frame >= length:
            raise ScriptError("%s: frame %d is past the declared length %d"
                              % (path, frame, length))
    return length, pads, description


def render(name, length, pads, description, source):
    lines = ["# frames: %d" % length,
             "# Generated by tools/make_movie.py from %s" % source]
    lines.extend("# " + text for text in description)
    lines.append("0 ." if pads.get(0, 0) == 0 else "0 " + letter_string(pads[0]))
    previous = pads.get(0, 0)
    for frame in range(1, length):
        bits = pads.get(frame, 0)
        if bits != previous:
            lines.append("%d %s" % (frame, letter_string(bits)))
            previous = bits
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scripts", nargs="+", type=Path)
    parser.add_argument("--out", type=Path, default=None,
                        help="output path or directory (default: next to the script)")
    args = parser.parse_args()
    for script in args.scripts:
        try:
            length, pads, description = parse(script)
        except (OSError, ScriptError) as error:
            print("FAIL: make-movie %s" % error)
            return 1
        name = script.name
        if name.endswith(".script.txt"):
            name = name[:-len(".script.txt")]
        else:
            name = script.stem
        if args.out is None:
            target = script.with_name(name + ".txt")
        elif args.out.is_dir() or len(args.scripts) > 1:
            args.out.mkdir(parents=True, exist_ok=True)
            target = args.out / (name + ".txt")
        else:
            target = args.out
        target.write_text(render(name, length, pads, description,
                                 "movies/" + script.name), encoding="utf-8")
        changes = sum(1 for frame in range(1, length)
                      if pads.get(frame, 0) != pads.get(frame - 1, 0))
        print("movie %s frames=%d events=%d" % (target, length, changes + 1))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
