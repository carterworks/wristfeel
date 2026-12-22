#!/usr/bin/env python3
"""Nothing we publish may hold ROM data: neither the files of this repository nor build/site."""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RUN = 32
HEX_LIST = re.compile(rb"(?:(?:0x|\$)?[0-9A-Fa-f]{2,8}u?[\s,]+){4,}")
HEX_WORD = re.compile(rb"(?:0x|\$)?([0-9A-Fa-f]{2,8})u?")


def rom_runs(rom):
    runs = {rom[at : at + RUN] for at in range(0, len(rom), RUN)}
    return {run for run in runs if len(set(run)) >= 8}


def holds(data, runs):
    return any(data[at : at + RUN] in runs for at in range(len(data) - RUN + 1))


def forms(data):
    """The bytes themselves, and those written out as lists of hexadecimal numbers."""
    yield data
    for match in HEX_LIST.finditer(data):
        words = HEX_WORD.findall(match.group())
        yield bytes.fromhex(b"".join(word for word in words if len(word) % 2 == 0).decode())


def main():
    rom = (ROOT / "rom" / "ristar.md").read_bytes()
    runs = rom_runs(rom)
    planted = rom[0x200 : 0x200 + 3 * RUN]
    if not all(
        any(holds(form, runs) for form in forms(plant))
        for plant in (planted, b", ".join(b"0x%02X" % byte for byte in planted) + b",")
    ):
        sys.exit("FAIL: rom-leaks does not find planted ROM data")
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        cwd=ROOT,
        capture_output=True,
        check=True,
    ).stdout.decode()
    files = [ROOT / name for name in listed.split("\0") if name]
    files += (ROOT / "build" / "site").glob("*")
    leaks = []
    for path in filter(Path.is_file, files):
        data = path.read_bytes()
        if any(holds(form, runs) for form in forms(data)):
            leaks.append("%s holds ROM data" % path.relative_to(ROOT))
        if str(Path.home()).encode() in data:
            leaks.append("%s holds the path of your home directory" % path.relative_to(ROOT))
    if leaks:
        sys.exit("\n".join([*leaks, "FAIL: rom-leaks"]))
    print("PASS: rom-leaks, %d files" % len(files))


if __name__ == "__main__":
    main()
