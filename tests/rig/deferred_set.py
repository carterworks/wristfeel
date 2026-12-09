#!/usr/bin/env python3
"""Write the D3 deferral set of candidate functions.

Each argument is a candidate directory named fn_<ADDR> with a meta.txt whose
sync= field lists the declared sync points.  The set contains every instruction
address of the function except its entry and those sync points.
"""

import argparse
import json
import os
import sys


def candidate_address(directory):
    name = os.path.basename(os.path.normpath(directory))
    if not name.startswith("fn_") or len(name) != 9:
        raise ValueError("%s: directory name is not fn_<ADDR>" % directory)
    return int(name[3:], 16)


def read_meta(directory):
    values = {}
    with open(os.path.join(directory, "meta.txt"), "r", encoding="utf-8") as handle:
        for line in handle:
            key, separator, value = line.rstrip("\n").partition("=")
            if separator:
                values[key.strip()] = value.strip()
    return values


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--functions", default="build/gen/functions.json")
    parser.add_argument("--out", required=True)
    parser.add_argument("candidates", nargs="+")
    args = parser.parse_args()

    try:
        with open(args.functions, "r", encoding="utf-8") as handle:
            functions = {
                item["address"]: item for item in json.load(handle)["functions"]
            }
    except (OSError, ValueError, KeyError) as error:
        print("FAIL: deferred-set %s" % error, file=sys.stderr)
        return 1

    deferred = set()
    for directory in args.candidates:
        try:
            address = candidate_address(directory)
            meta = read_meta(directory)
            sync = [int(value, 16) for value in meta.get("sync", "").split(",") if value]
        except (OSError, ValueError) as error:
            print("FAIL: deferred-set %s" % error, file=sys.stderr)
            return 1
        function = functions.get(address)
        if function is None:
            print("FAIL: deferred-set %06X is not a function" % address, file=sys.stderr)
            return 1
        instructions = [insn["address"] for insn in function["instructions"]]
        for point in sync:
            if point not in instructions:
                print("FAIL: deferred-set %06X sync point %06X is not an instruction"
                      % (address, point), file=sys.stderr)
                return 1
        deferred.update(
            addr for addr in instructions if addr != address and addr not in sync
        )

    with open(args.out, "w", encoding="utf-8", newline="\n") as handle:
        for address in sorted(deferred):
            handle.write("%06X\n" % address)
    return 0


if __name__ == "__main__":
    sys.exit(main())
