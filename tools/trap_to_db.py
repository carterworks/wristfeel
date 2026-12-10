#!/usr/bin/env python3
"""Turn a trap report written by the game into the database edge it asks for.

Without --apply nothing is written: the tool prints the edge for
db/indirect.txt, the regression movie it would copy and the steps a worker
still does by hand. With --apply it adds the edge through tools/db.py (the
file's only writer, which keeps it sorted) and writes the regression movie.
"""

import argparse
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
FRAMES_AFTER_TRAP = 300
EDGE_KINDS = {"c": "jsr", "j": "jmp", "v": "vector"}
UNKNOWN_RE = re.compile(r"^(?:TRAP )?UNKNOWN TARGET ([0-9A-F]{6}) from ([0-9A-F]{6}) kind (.)$")
MOVIE_LINE_RE = re.compile(r"^(\d+)\s+(\S+)\s*$")


class ReportError(Exception):
    pass


def read_report(path):
    fields = {}
    try:
        with open(path, "r", encoding="utf-8") as handle:
            lines = handle.read().splitlines()
    except OSError as error:
        raise ReportError("cannot read %s: %s" % (path, error.strerror))
    if not lines or lines[0] != "# ristar trap report":
        raise ReportError("%s is not a trap report (first line is not '# ristar trap report')" % path)
    for line in lines[1:]:
        if not line or line.startswith(" ") or line.startswith("#"):
            continue
        key, sep, value = line.partition(": ")
        if sep:
            fields.setdefault(key, value)
    for key in ("trap", "frame", "session"):
        if key not in fields:
            raise ReportError("%s has no '%s:' line" % (path, key))
    return fields


def missing_edge(fields):
    match = UNKNOWN_RE.match(fields["trap"])
    if not match:
        return None
    target, site, kind = match.groups()
    return kind, site, target


def read_edges(db):
    path = os.path.join(db, "indirect.txt")
    with open(path, "r", encoding="utf-8") as handle:
        return path, [line.split() for line in handle.read().splitlines() if line.strip()]


def regression_movie_text(session, trap_frame, fields, report):
    last_frame = trap_frame + FRAMES_AFTER_TRAP
    out = [
        "# Regression movie from a trap report: %s" % fields["trap"],
        "# The game trapped in frame %d; the inputs stop %d frames later." % (trap_frame, FRAMES_AFTER_TRAP),
        "# Source: %s (report %s)." % (os.path.basename(session), os.path.basename(report)),
    ]
    with open(session, "r", encoding="utf-8") as handle:
        for line in handle.read().splitlines():
            match = MOVIE_LINE_RE.match(line)
            if match and int(match.group(1)) <= last_frame:
                out.append("%s %s" % (match.group(1), match.group(2)))
    return "\n".join(out) + "\n", last_frame + 1


def movie_name(fields, edge, report):
    base = os.path.splitext(os.path.basename(report))[0]
    if edge:
        return "trap_%s_%s_%s.txt" % (edge[1], edge[2], base)
    return "trap_%s.txt" % base


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("report")
    parser.add_argument("--db", default=os.path.join(ROOT, "db"))
    parser.add_argument("--movies", default=os.path.join(ROOT, "movies", "reports"))
    parser.add_argument("--rom", default="rom/ristar.md")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args(argv)

    try:
        fields = read_report(args.report)
    except ReportError as error:
        print("trap-to-db: %s" % error, file=sys.stderr)
        return 1

    trap_frame = int(fields["frame"])
    edge = missing_edge(fields)
    print("report:  %s" % args.report)
    print("trap:    %s (frame %d)" % (fields["trap"], trap_frame))

    edges_path, edges = read_edges(args.db)
    edge_line = None
    if edge is None:
        print("edge:    none: this trap is not an unknown indirect target, so no line of %s can fix it" % edges_path)
    elif edge[0] not in EDGE_KINDS:
        print("edge:    none: kind %s is a return to an address no function starts at; %s holds jsr (c), jmp (j) and vector (v) edges only"
              % (edge[0], edges_path))
    else:
        kind, site, target = edge
        edge_line = "%s %s %s" % (kind, site, target)
        if [kind, site, target] in edges:
            print("edge:    %s is already in %s: the binary is older than the database; re-translate and rebuild" % (edge_line, edges_path))
            edge_line = None
        else:
            print("edge:    the %s at %s jumped to %s, which no translated function starts at; the line for %s is:"
                  % (EDGE_KINDS[kind], site, target, edges_path))
            print(edge_line)
            print("evidence (db/indirect.txt has no comment syntax; this belongs in the per-site sidecar once it exists):")
            print("  %s observed at frame %d; report %s; session %s"
                  % (edge_line, trap_frame, os.path.basename(args.report), os.path.basename(fields["session"])))

    session = fields["session"]
    movie_text = None
    if session == "none" or not os.path.isfile(session):
        print("movie:   none: the report names no session file that still exists (%s)" % session)
    else:
        movie_text, frames = regression_movie_text(session, trap_frame, fields, args.report)
        movie_path = os.path.join(args.movies, movie_name(fields, edge, args.report))
        print("movie:   %s (the session's inputs up to frame %d)" % (movie_path, frames - 1))
        print("replay:  ./dev -- build/ristar-headless --rom %s --movie %s --frames %d"
              % (args.rom, os.path.relpath(movie_path, ROOT) if movie_path.startswith(ROOT + os.sep) else movie_path, frames))

    if args.apply:
        if edge_line:
            result = subprocess.run([sys.executable, os.path.join(HERE, "db.py"), "--db", args.db,
                                     "add-edge", edge[0], edge[1], edge[2]],
                                    capture_output=True, text=True)
            if result.returncode != 0:
                print("trap-to-db: tools/db.py add-edge failed: %s" % (result.stderr or result.stdout).strip(), file=sys.stderr)
                return 1
            print("applied: %s" % result.stdout.strip())
        if movie_text is not None:
            os.makedirs(args.movies, exist_ok=True)
            with open(movie_path, "w", encoding="utf-8") as handle:
                handle.write(movie_text)
            print("applied: wrote %s" % movie_path)
    else:
        print("nothing written (dry run); APPLY=1 adds the edge and writes the movie")

    print("next steps, by hand:")
    if edge:
        print("  1. Read the WHOLE table the %s at %s indexes, from the ROM, and justify its bound: every entry is" % (EDGE_KINDS.get(edge[0], "transfer"), edge[1]))
        print("     an edge of this site, not only %s; add the others the same way and record why the table ends where it does." % edge[2])
        print("     A merge in progress adds db/indirect_sites.txt (a reason per site) and the gate check-indirect-surface,")
        print("     which treats an observed edge outside a reasoned table as a refutation of that reason.")
    else:
        print("  1. Find out from the trap line and the transfers in the report what the translation is missing.")
    print("  2. ./dev translate, then ./dev build.")
    print("  3. Replay the regression movie past the trap frame (the replay command above) and add it to the checks.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
