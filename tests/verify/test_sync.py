#!/usr/bin/env python3
"""check-sync-lists: the sync= parser and the deferral set.

Each case is a tiny hand-assembled 68000 program with one loop, one hardware
write and one long straight-line path.  The real translator runs on it; the
accepted case must write the expected deferred.txt, and every violation must
fail with the function, rule and address in the message.
"""

import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TRANSLATE = os.path.join(ROOT, "tools", "translate.py")

HARDWARE_LOOP = 0x200
PLAIN_LOOP = 0x300
LONG_PATH = 0x400
OUTSIDE = 0xFFEA70


def words(*values):
    return b"".join(word.to_bytes(2, "big") for word in values)


def longs(*values):
    return b"".join((value & 0xFFFFFFFF).to_bytes(4, "big") for value in values)


def moveq(value, reg):
    return words(0x7000 | (reg << 9) | (value & 0xFF))


def dbf(reg, addr, target):
    return words(0x51C8 | reg, (target - (addr + 2)) & 0xFFFF)


def move_w_d0_to_absolute(address):
    return words(0x33C0) + longs(address)


RTS = words(0x4E75)
NOP = words(0x4E71)
SUBQ_W_1_D0 = words(0x5340)


class Rom:
    def __init__(self, size=0x2000):
        self.data = bytearray(b"\x60\xfe" * (size // 2))
        self.data[0:4] = longs(0xFFFE00)
        self.data[4:8] = longs(0x200)
        for offset in range(8, 0x100, 4):
            self.data[offset:offset + 4] = longs(0x100)
        self.data[0x100:0x102] = words(0x4E73)

    def put(self, addr, data):
        self.data[addr:addr + len(data)] = data
        return addr + len(data)

    def bytes(self):
        return bytes(self.data)


def make_rom():
    rom = Rom()
    at = rom.put(HARDWARE_LOOP, moveq(1, 0))
    at = rom.put(at, move_w_d0_to_absolute(0xC00004))
    at = rom.put(at, dbf(0, at, HARDWARE_LOOP + 2))
    rom.put(at, RTS)

    at = rom.put(PLAIN_LOOP, moveq(3, 0))
    at = rom.put(at, SUBQ_W_1_D0)
    at = rom.put(at, dbf(0, at, PLAIN_LOOP + 2))
    rom.put(at, RTS)

    at = rom.put(LONG_PATH, moveq(100, 0))
    for _ in range(50):
        at = rom.put(at, NOP)
    at = rom.put(at, dbf(0, at, LONG_PATH + 2))
    rom.put(at, RTS)
    return rom.bytes()


class Case:
    def __init__(self, name, replacements, accepted, expected=()):
        self.name = name
        self.replacements = replacements
        self.accepted = accepted
        self.expected = expected


CASES = [
    Case(
        "accepted hardware loop",
        "000200 hardware_loop sync=000202\n",
        True,
        ("deferred:000208\n00020C\n",),
    ),
    Case(
        "sync point is not an instruction start",
        "000200 hardware_loop sync=000203\n",
        False,
        ("function 000200", "000203", "not an instruction start"),
    ),
    Case(
        "hardware write is not a sync point",
        "000200 hardware_loop sync=\n",
        False,
        ("function 000200", "000202", "C00004", "not a sync point"),
    ),
    Case(
        "loop has no sync point",
        "000300 plain_loop sync=\n",
        False,
        ("function 000300", "cycle through 000302", "no sync point"),
    ),
    Case(
        "lump cost above 1120",
        "000400 long_path sync=000402\n",
        False,
        ("function 000400", "000402", "more than 1120"),
    ),
    Case(
        "entry listed as a sync point",
        "000200 hardware_loop sync=000200\n",
        False,
        ("function 000200", "lists the entry", "000200"),
    ),
    Case(
        "in-image entry without a sync field",
        "000200 hardware_loop\n",
        False,
        ("000200", "needs an explicit sync= field"),
    ),
    Case(
        "outside-image line keeps the two-field form",
        "FFEA70 ram_FFEA70\n000200 hardware_loop sync=000202\n",
        True,
        ("deferred:000208\n00020C\n",),
    ),
    Case(
        "outside-image line rejects sync=",
        "FFEA70 ram_FFEA70 sync=FFEA70\n",
        False,
        ("FFEA70", "outside the image", "cannot have a sync="),
    ),
]


def write_case(case, directory):
    os.makedirs(directory)
    rom = os.path.join(directory, "rom.bin")
    with open(rom, "wb") as handle:
        handle.write(make_rom())
    db = os.path.join(directory, "db")
    os.makedirs(db)
    with open(os.path.join(db, "entries.txt"), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write("000200 hardware loop\n")
        handle.write("000300 plain loop\n")
        handle.write("000400 long path\n")
    with open(os.path.join(db, "indirect.txt"), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write("")
    with open(os.path.join(db, "names.json"), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write('{"functions": {}, "ram": {}}\n')
    replacements = os.path.join(directory, "replacements.txt")
    with open(replacements, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(case.replacements)
    return rom, db, replacements


def run_case(case, root):
    directory = os.path.join(root, case.name.replace(" ", "_"))
    rom, db, replacements = write_case(case, directory)
    out = os.path.join(directory, "gen")
    result = subprocess.run(
        [sys.executable, TRANSLATE, "--rom", rom, "--db", db, "--out", out,
         "--replacements", replacements, "--quiet"],
        capture_output=True, text=True, cwd=ROOT,
    )
    if case.accepted:
        if result.returncode != 0:
            return "exit %d, expected 0\n%s%s" % (
                result.returncode, result.stdout, result.stderr,
            )
        for expected in case.expected:
            if expected.startswith("deferred:"):
                path = os.path.join(out, "deferred.txt")
                with open(path, "r", encoding="utf-8") as handle:
                    text = handle.read()
                if text != expected[len("deferred:"):]:
                    return "deferred.txt is %r, expected %r" % (text, expected)
        return None
    if result.returncode == 0:
        return "translation succeeded, expected a failure"
    output = result.stdout + result.stderr
    for needle in case.expected:
        if needle not in output:
            return "output lacks %r:\n%s" % (needle, output.strip())
    return None


def main():
    root = os.path.join(ROOT, "build", "tests", "verify",
                        "sync-%d" % os.getpid())
    if os.path.isdir(root):
        shutil.rmtree(root)
    os.makedirs(root)
    failures = 0
    try:
        for case in CASES:
            try:
                error = run_case(case, root)
            except Exception as failure:
                error = "%s: %s" % (type(failure).__name__, failure)
            if error is None:
                print("ok %s" % case.name)
            else:
                failures += 1
                print("not ok %s: %s" % (case.name, error))
    finally:
        shutil.rmtree(root, ignore_errors=True)
    if failures:
        print("FAIL: check-sync-lists %d of %d cases failed"
              % (failures, len(CASES)))
        return 1
    print("PASS: check-sync-lists cases=%d" % len(CASES))
    return 0


if __name__ == "__main__":
    sys.exit(main())
