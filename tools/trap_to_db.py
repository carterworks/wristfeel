#!/usr/bin/env python3
"""Add the jump target a trap report names to db/indirect.txt, and keep its inputs as a movie."""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FRAMES_AFTER_TRAP = 300


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: ./dev -- python3 tools/trap_to_db.py REPORT.trap")
    report = Path(sys.argv[1])
    fields = dict(re.findall(r"^(\w[\w ]*): (.*)$", report.read_text(), re.M))
    unknown = re.search(r"UNKNOWN TARGET ([0-9A-F]{6}) from ([0-9A-F]{6}) kind ([cjv])$", fields["trap"])
    if not unknown:
        sys.exit("no database line can fix this trap: %s" % fields["trap"])
    target, site, kind = unknown.groups()

    database = ROOT / "db" / "indirect.txt"
    edge = "%s %s %s" % (kind, site, target)
    edges = database.read_text().splitlines()
    if edge in edges:
        sys.exit("%s is already in db/indirect.txt: rebuild" % edge)
    database.write_text("\n".join(sorted([*edges, edge], key=lambda line: line.split()[1:] + line.split()[:1])) + "\n")
    print("added to db/indirect.txt: %s" % edge)
    print("other entries of the table read at %s are probably missing too" % site)

    session = Path(fields["session"])
    if session.is_file():
        last_frame = int(fields["frame"]) + FRAMES_AFTER_TRAP
        inputs = [
            line
            for line in session.read_text().splitlines()
            if line[:1].isdigit() and int(line.split()[0]) <= last_frame
        ]
        movie = ROOT / "movies" / ("trap_%s_%s.txt" % (site, target))
        movie.write_text("\n".join(["# frames: %d" % (last_frame + 1), *inputs]) + "\n")
        print("wrote %s; when it plays without a trap: ./dev movies-record" % movie.relative_to(ROOT))


if __name__ == "__main__":
    main()
