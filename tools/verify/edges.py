"""Who calls or jumps to whom, from the translation's functions.json and the lists in db/."""

import json
import os
from collections import defaultdict

from m68k.decode import decode

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
FUNCTIONS = os.path.join(ROOT, "build", "gen", "functions.json")
TABLES = os.path.join(ROOT, "db", "tables.txt")
INDIRECT = os.path.join(ROOT, "db", "indirect.txt")
INPUTS = (FUNCTIONS, TABLES, INDIRECT)


def _records(path):
    with open(path, encoding="utf-8") as handle:
        return [line.split() for line in handle if line.strip() and line[0] != "#"]


def tables():
    """{site: (table bases, targets)} of the calls and jumps through a proven table."""
    return {int(site, 16): (frozenset(int(base, 16) for base in bases.split(",")),
                            frozenset(int(target, 16) for target in targets))
            for site, bases, *targets in _records(TABLES)}


def observed():
    """{site: targets} of the calls and jumps through a pointer; more targets may exist."""
    found = defaultdict(set)
    for _kind, site, target in _records(INDIRECT):
        found[int(site, 16)].add(int(target, 16))
    return found


def callers(functions, rom):
    """{function: {(caller, site)}}; the site of a caller that falls through is the callee itself."""
    entries = {item["address"] for item in functions}
    through = {site: set(targets) for site, (_bases, targets) in tables().items()}
    for site, targets in observed().items():
        through.setdefault(site, set()).update(targets)
    found = defaultdict(set)
    for item in functions:
        caller = item["address"]
        for call in item["calls"]:
            if call["target"] != "indirect":
                found[call["target"]].add((caller, call["site"]))
        for leave in item["exits"]:
            target, site = leave.get("target"), leave["site"]
            if target in entries:
                falls = target == site + decode(rom, site).length
                found[target].add((caller, target if falls else site))
        for insn in item["instructions"]:
            site = insn["address"]
            if site in entries:
                found[site].add((caller, site))
            for target in through.get(site, ()):
                found[target].add((caller, site))
    return found


def read_functions():
    with open(FUNCTIONS, encoding="utf-8") as handle:
        return json.load(handle)["functions"]
