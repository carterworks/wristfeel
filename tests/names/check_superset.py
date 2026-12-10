#!/usr/bin/env python3
"""names.h keeps every identifier a committed header defined.

Accepted hand-written functions and candidates compile against names.h, so a
name that disappears breaks them; tests/names/committed_identifiers.txt lists
the identifiers of the header as committed (names only, no values)."""
import re
import sys

DEFINED_RE = re.compile(
    r"^#define (\w+)"
    r"|^static inline [^\n(]*?(\w+)\("
    r"|^void (\w+)\(struct cpu \*c\);$",
    re.M,
)


def defined_identifiers(text):
    return {next(group for group in match.groups() if group)
            for match in DEFINED_RE.finditer(text)}


def main(argv):
    if len(argv) != 3:
        print("usage: check_superset.py IDENTIFIERS_TXT NAMES_H")
        print("FAIL: check-names-superset usage")
        return 1
    with open(argv[1], encoding="utf-8") as handle:
        wanted = [line.strip() for line in handle if line.strip()]
    with open(argv[2], encoding="utf-8") as handle:
        defined = defined_identifiers(handle.read())
    missing = [name for name in wanted if name not in defined]
    for name in missing:
        print("missing: %s" % name)
    if missing:
        print("FAIL: check-names-superset %d of %d committed identifiers "
              "missing from %s" % (len(missing), len(wanted), argv[2]))
        return 1
    print("PASS: check-names-superset committed=%d defined=%d"
          % (len(wanted), len(defined)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
