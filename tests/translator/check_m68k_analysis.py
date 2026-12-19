#!/usr/bin/env python3
"""Byte-for-byte parity of translator/m68k-analysis with tools/m68k (analysis, jumptables, indirect_db, objscript, deferral).

Usage: ./dev -- python3 tests/translator/check_m68k_analysis.py [--no-rom] [--rom PATH]

Both sides run the same cases: Python in this process, Rust through
build/cargo/release/m68k-analysis-dump (one JSON case per input line, each
answer ends with @@END).  Only counts and the place of a difference are
printed, never generated content or ROM bytes.
"""

import argparse
import json
import random
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

import analyze as analyze_tool  # noqa: E402
from m68k import deferral, indirect_db, objscript  # noqa: E402
from m68k.analysis import Analysis, analyze  # noqa: E402
from m68k.decode import format_insn  # noqa: E402
from m68k.image import Image  # noqa: E402

NAME = "check-m68k-analysis"
TRANSLATOR = ROOT / "translator"
DUMP = ROOT / "build" / "cargo" / "release" / "m68k-analysis-dump"
ROM = ROOT / "rom" / "ristar.md"
DB = ROOT / "db"
RAM_CODE_BASE = 0xFF9000
RAM_CODE = ROOT / "build" / "gen" / "ramcode_ff9000.bin"
REPLACEMENTS = ROOT / "src" / "game" / "replacements.txt"
FUNCTIONS_JSON = ROOT / "build" / "gen" / "functions.json"
DEFERRED = ROOT / "build" / "gen" / "deferred.txt"
MAX_REPORTED = 10
RANDOM_SEEDS = (1, 2, 3, 4, 5, 6)
DIGITS = bytes((48 + value) & 0xFF for value in range(256))


def js(value):
    return json.dumps(value, separators=(",", ":"))


def ints(values):
    return ",".join(str(value) for value in values)


def python_bool(value):
    return "True" if value else "False"


def error_line(error):
    return f"ERROR {type(error).__name__}: {error}"


def ea_fields(operand):
    if operand is None:
        return "None"
    return (
        f"{operand.mode},{operand.reg},{operand.disp},{operand.xreg},"
        f"{operand.xareg},{operand.xlong},{operand.value}"
    )


def insn_line(insn):
    return (
        f"{insn.addr}|{insn.length}|{insn.op}|{insn.size}|{ea_fields(insn.src)}|"
        f"{ea_fields(insn.dst)}|{insn.cond}|{insn.target}|{insn.flow}|{insn.extra!r}|"
        f"{','.join(map(str, insn.words))}|{format_insn(insn)}"
    )


def site_db_dump(db, image, out):
    for site, records in db.tables.items():
        for r in records:
            out.append(
                f"sdb table {site} {r.site} {js(r.kind)} {r.base} {r.stride} {r.count} "
                f"{js(r.bound)} {ints(r.cited)} {r.via} {r.line} slots={ints(r.slots())}"
            )
    for site, (state, where, line) in db.fields.items():
        out.append(f"sdb field {site} {js(state)} {js(where)} {line}")
    for site, items in db.consts.items():
        for target, writers, line in items:
            text = ";".join(f"{addr}+{disp}" for addr, disp in writers)
            out.append(f"sdb const {site} {target} {text} {line}")
    for site, items in db.specs.items():
        for target, rule, origin, line in items:
            out.append(f"sdb spec {site} {target} {js(rule)} {ints(origin)} {line}")
    for site, (why, line) in db.open.items():
        out.append(f"sdb open {site} {js(why)} {line}")
    for site, targets in db.noise.items():
        out.append(f"sdb noise {site} " + ",".join(f"{t}:{n}" for t, n in targets.items()))
    for site, records in db.lists.items():
        for r in records:
            out.append(
                f"sdb list {site} {r.site} {r.base} {r.stride} {r.count} "
                f"{ints(r.cited)} {r.via} {r.line}"
            )
    for site, items in db.walks.items():
        for role, interp, roots, line in items:
            text = ";".join(f"{kind}:{table}:{count}" for kind, table, count in roots)
            out.append(f"sdb walk {site} {js(role)} {interp} {text} {line}")
    for site, items in db.ranges.items():
        for start, end, irq, line in items:
            out.append(f"sdb range {site} {start} {end} {irq} {line}")
    for site, (other, line) in db.siblings.items():
        out.append(f"sdb sibling {site} {other} {line}")
    for site, items in db.beyonds.items():
        for value, target, (kind, cited), line in items:
            out.append(f"sdb beyond {site} {value} {target} {js(kind)} {ints(cited)} {line}")
    for var, (values, line) in db.domains.items():
        out.append(f"sdb domain {var} {ints(sorted(values))} {line}")
    for number, note in db.notes.items():
        out.append(f"sdb note {number} {js(note)}")
    if None not in db.specs:
        out.append(f"sdb all_sites {ints(db.all_sites())}")
    out.append(f"sdb spec_targets {ints(db.spec_targets())}")
    record_sites = db.record_sites()
    out.append(f"sdb record_sites {ints(record_sites)}")
    queried = sorted(set(record_sites) | set(db.fields) | set(db.open) | set(db.consts))
    for site in queried:
        base, kind, stride, bound = db.describe(site)
        out.append(
            f"sdb site {site} open={python_bool(db.is_open(site))} "
            f"describe={base},{js(kind)},{stride},{js(bound)}"
        )
    if image is None:
        return
    for site in record_sites:
        try:
            out.append(f"sdb reasoned {site} {ints(db.reasoned_targets(site, image))}")
        except Exception as error:
            out.append(f"sdb reasoned {site} {error_line(error)}")
    for site, items in db.walks.items():
        for _, interp, roots, _ in items:
            try:
                result = objscript.walk(image, interp, roots)
            except Exception as error:
                out.append(f"sdb walk_result {site} {error_line(error)}")
                continue
            parts = [
                f"{js(role)}={ints(targets)}" for role, targets in result.items()
                if role not in ("scripts", "ops")
            ]
            parts.append(f"scripts={result['scripts']}")
            parts.append(f"ops={result['ops']}")
            out.append(f"sdb walk_result {site} {';'.join(parts)}")
    for site, items in db.ranges.items():
        for start, end, _, _ in items:
            starts = indirect_db.instruction_starts(image, start, end)
            out.append(f"sdb range_starts {site} {'None' if starts is None else ints(starts)}")


def analysis_dump(analysis, image, out):
    out.append(f"entries {ints(analysis.entries)}")
    out.append(f"entry_set {ints(sorted(analysis._entry_set))}")
    for entry, function in analysis.functions.items():
        out.append(
            f"function {entry} {function.entry} {js(function.name)} "
            f"tail={ints(function.tail_calls)} calls={ints(function.calls)}"
        )
        out.append("lengths " + ",".join(
            f"{addr}:{length}" for addr, length in function.insn_lengths.items()
        ))
        for addr, insn in function.insns.items():
            out.append(f"insn {addr} {insn_line(insn)}")
    for addr, name in analysis.names.items():
        out.append(f"name {addr} {js(name)}")
    for addr, note in analysis.db_entries.items():
        out.append(f"db_entry {addr} {js(note)}")
    for addr, edges in analysis.indirect.items():
        out.append(f"indirect {addr} " + ",".join(f"{js(kind)}:{target}" for kind, target in edges))
    for (addr, target), insn in analysis.external_targets.items():
        out.append(f"external {addr} {target} {None if insn is None else insn.addr}")
    for addr, (length, conflict) in analysis.overlaps.items():
        out.append(f"overlap {addr} {length} {conflict}")
    for addr, insn in analysis.unresolved_indirect_sites.items():
        out.append(f"unresolved {addr} {insn.op}")
    out.append(f"illegal {ints(sorted(analysis.illegal_reached))}")
    out.append(f"static {ints(sorted(analysis.static_targets))}")
    out.append(f"speculative {ints(sorted(analysis.speculative_entries))}")
    out.append("duplicated " + ",".join(f"{a}:{c}" for a, c in analysis.duplicated.items()))
    for site, table in analysis.jump_tables.items():
        out.append(
            f"table {site} {table.site} {table.base} {js(table.kind)} {js(table.idiom)} "
            f"{table.stride} {js(table.bound)} {ints(table.targets)}"
        )
    out.append("classes " + ",".join(f"{s}:{c}" for s, c in analysis.indirect_classes.items()))
    sites = sorted({
        addr for function in analysis.functions.values()
        for addr, insn in function.insns.items() if insn.flow in ("jumpind", "callind")
    })
    for site in sites:
        out.append(
            f"indirect_targets {site} j={ints(analysis._indirect_targets(site, 'j'))} "
            f"c={ints(analysis._indirect_targets(site, 'c'))}"
        )
    out.append(f"instruction_starts {ints(sorted(analysis.instruction_starts))}")
    for match in re.finditer(rb"[^\x00]+", bytes(analysis.code_map)):
        out.append(f"code_map {match.start()} {match.group().translate(DIGITS).decode('latin-1')}")
    site_db_dump(analysis.site_db, image, out)
    out.append(
        f"stats {len(analysis.functions)} {len(analysis.instruction_starts)} "
        f"{analysis.duplicated_instruction_count()}"
    )


def build_image(case):
    if "rom" not in case and not case.get("segments"):
        return None
    image = Image.from_rom(case["rom"]) if "rom" in case else Image()
    for base, path, name in case.get("segments", ()):
        image.add_segment(base, Path(path).read_bytes(), name)
    return image


def read_sync_points_text(text, work):
    if text is None:
        return deferral.read_sync_points(None)
    path = work / "sync.txt"
    path.write_bytes(text.encode("utf-8"))
    return deferral.read_sync_points(str(path))


def python_case(case, work):
    objscript._CACHE.clear()
    op = case["op"]
    out = []
    if op == "analyze":
        image = build_image(case)
        try:
            result = analyze(image, case.get("db"))
        except Exception as error:
            return [error_line(error)]
        out.append(js(result.to_json()))
        out.append("@@DUMP")
        analysis_dump(result, image, out)
    elif op == "load":
        image = build_image(case)
        try:
            result = Analysis.load(case["path"], image)
        except Exception as error:
            return [error_line(error)]
        out.append(js(result.to_json()))
        out.append("@@DUMP")
        analysis_dump(result, image, out)
    elif op == "sites":
        try:
            db = indirect_db.parse(case["text"], case["path"])
        except Exception as error:
            return [error_line(error)]
        site_db_dump(db, None, out)
    elif op == "json":
        try:
            out.append(js(json.loads(case["text"])))
        except Exception as error:
            out.append(error_line(error))
    elif op == "deferral_parse":
        try:
            addresses = deferral.parse_set(case["text"], case["origin"])
        except Exception as error:
            return [error_line(error)]
        out.append(f"set {ints(addresses)}")
        out.append(js(deferral.format_set(addresses)))
        out.append(js(deferral.table_source(addresses)))
    elif op == "deferral_format":
        out.append(js(deferral.format_set(case["addresses"])))
        out.append(js(deferral.table_source(case["addresses"])))
    elif op == "sync_points":
        try:
            points = read_sync_points_text(case.get("text"), work)
        except Exception as error:
            return [error_line(error)]
        out.append("points " + ",".join(f"{p}:{e}" for p, e in points.items()))
    elif op == "deferral_check":
        if "sync_text" in case:
            try:
                sync = read_sync_points_text(case["sync_text"], work)
            except Exception as error:
                return [error_line(error)]
        else:
            sync = {point: entry for point, entry in case["sync_pairs"]}
        with open(case["functions"], "r", encoding="utf-8") as handle:
            functions = json.load(handle)["functions"]
        for addresses in case["checks"]:
            try:
                deferral.check(functions, addresses, sync)
                out.append("OK")
            except Exception as error:
                out.append(error_line(error))
    else:
        raise ValueError(f"unknown op {op!r}")
    return out


# ---------------------------------------------------------------- ROM-free inputs

def assemble_interpreter(data, site=0x1000, scripts=0x1100):
    """A tiny object-script interpreter in the image for the walk records."""
    def put(addr, *words):
        for index, word in enumerate(words):
            data[addr + 2 * index:addr + 2 * index + 2] = (word & 0xFFFF).to_bytes(2, "big")

    def bra_w(addr, target):
        put(addr, 0x6000, target - (addr + 2))

    table = site + 0x12
    resume = site + 4
    put(site, 0x4EFB, 0x1000 | (table - (site + 2)))
    put(resume, 0x4E71, 0x6000, (site - (resume + 4)) & 0xFFFF)
    handlers = [site + 0x40, site + 0x50, site + 0x60, site + 0x70, site + 0x80, site + 0xA0]
    for index, handler in enumerate(handlers):
        bra_w(table + 4 * index, handler)
    put(table + 4 * len(handlers), 0x4E75)
    bra_w(handlers[0], resume)
    put(handlers[1], 0x101A)
    bra_w(handlers[1] + 2, resume)
    put(handlers[2], 0x4E92, 0x4E75)
    put(handlers[3], 0x3012, 0xD4C0)
    bra_w(handlers[3] + 4, resume)
    put(handlers[4], 0x3012, 0xD08A, 0x2140, 0x0024, 0x548A)
    bra_w(handlers[4] + 10, resume)
    put(handlers[5], 0x101A, 0x4A00, 0x6B04)
    bra_w(handlers[5] + 6, resume)
    put(handlers[5] + 10, 0x4E75)
    script = bytes([0x04, 0x55, 0x10, 0x00, 0x20, 0x14, 0x00, 0x0C, 0x00, 0x10])
    data[scripts:scripts + len(script)] = script
    data[scripts + 0x18] = 0x08
    data[scripts + 0x30] = 0x14
    data[scripts + 0x31] = 0x80
    block = scripts + 0x100
    data[block:block + 6] = bytes([0x00, 0x01, 0x00, 0x10, 0x00, 0x20])
    data[block + 0x10:block + 0x14] = bytes([0x00, 0x00, 0x04, 0x00])
    data[block + 0x20] = 0x08
    master = scripts + 0x200
    put(master, block - master)
    return site, scripts, block, master


def crafted_rom(seed):
    rng = random.Random(seed)
    size = 0x4000
    data = bytearray(b"\x60\xfe" * (size // 2))
    data[0:4] = (0xFFFE00).to_bytes(4, "big")
    data[4:8] = (0x200).to_bytes(4, "big")
    for offset in range(8, 0x100, 4):
        data[offset:offset + 4] = (0x100).to_bytes(4, "big")
    data[0x100:0x102] = b"\x4e\x73"
    code = [
        0x4EB9, 0x0000, 0x0400,
        0x4EB9, 0x0000, 0x1000,
        0x4EB9, 0x00FF, 0x8000,
        0x4EB8, 0x8100,
        0x4E71,
        0x4E75,
    ]
    for index, word in enumerate(code):
        data[0x200 + 2 * index:0x202 + 2 * index] = word.to_bytes(2, "big")
    for addr in range(0x400, 0x1000, 2):
        data[addr:addr + 2] = rng.getrandbits(16).to_bytes(2, "big")
    data[0x0FFE:0x1000] = b"\x4e\x75"
    for addr in range(0x2000, 0x3000, 2):
        data[addr:addr + 2] = rng.getrandbits(16).to_bytes(2, "big")
    # Two speculative roots that each call a fresh routine: the order in which
    # their functions are built shows in analysis.json.
    for root, callee in ((0x3000, 0x3100), (0x3010, 0x3110)):
        data[root:root + 8] = bytes([0x4E, 0xB9]) + callee.to_bytes(4, "big") + b"\x4e\x75"
        data[callee:callee + 2] = b"\x4e\x75"
    interp = assemble_interpreter(data)
    ram = bytearray(rng.getrandbits(8) for _ in range(0x1000))
    ram[0:6] = bytes([0x4E, 0xF9, 0x00, 0x00, 0x02, 0x16])
    ram[0x100:0x102] = b"\x4e\x75"
    return bytes(data), bytes(ram), interp


def random_rom(seed):
    rng = random.Random(seed)
    size = 0x10000
    data = bytearray(rng.getrandbits(8) for _ in range(size))
    data[0:4] = (0xFFFE00).to_bytes(4, "big")
    for offset in range(4, 0x100, 4):
        data[offset:offset + 4] = rng.randrange(0x100, size, 2).to_bytes(4, "big")
    reset = int.from_bytes(data[4:8], "big")
    data[reset:reset + 10] = bytes([0x4E, 0xB9, 0x00, 0xFF, 0x80, 0x00, 0x4E, 0xF8, 0x81, 0x00])
    ram = bytearray(rng.getrandbits(8) for _ in range(0x1000))
    return bytes(data), bytes(ram)


def write_db(directory, files):
    directory.mkdir(parents=True, exist_ok=True)
    for name, text in files.items():
        if text is not None:
            (directory / name).write_bytes(text.encode("utf-8"))
    return str(directory)


def crafted_db(interp):
    site, scripts, block, master = interp
    sites = "\n".join([
        "# crafted records for every record kind",
        "table 1060 bra 1012 4 6 limit@1004 -- the interpreter's slots",
        "table 0404 long 2000 4 3 writers@0400,0402",
        "table 0406 woff 2010 2 4 next@2018 via@0400",
        "table 0408 uwoff 2020 2 2 bytes@2000,1,4,2",
        "table 0408 bra 0200 2 2 ctl@0204",
        f"list 040A 2030 6 2 term@203C via@{site:06X}",
        f"walk 1060 call interp@{site:06X} S:{scripts:06X},B:{block:06X},M:{master:06X}:1",
        f"walk 1062 obj:+24 interp@{site:06X} S:{scripts:06X}",
        "range 040C 0200 0216 irq@0100",
        "range 040E 0200 0201 irq@0100",
        "field 0410 open abs:FF0000",
        "field 0412 closed abs:FF0004",
        "field 0414 hand obj:+10",
        "const 0412 0400 writer@0420,0424+10",
        "const 0412 0402 writer@0428 -- second constant",
        "spec 0406 0FFE trailing-slot from@2010",
        "spec - 0216 one-past-end from@2012",
        "spec - 3000 caller-order from@2014",
        "spec - 3010 caller-order from@2016",
        "open 0410 the pointer comes from RAM",
        "noise 0404 0100 an interrupt",
        "noise 0404 0102 -- why",
        "sibling 0406 0408 -- same RAM index",
        "beyond 0406 5 0400 writer@0430,0432",
        "beyond 0406 6 crash domain@FF0010",
        "domain FF0010 0-3,7,A-B -- the values",
        "  ",
        "table 0418 bra 2000 2 3 inline@2004 # trailing comment",
    ]) + "\n"
    names = json.dumps({
        "functions": {"000200": "boot", "0x400": "caf\u00e9 \u2603", "1_000": 7, "000216": None},
        "ram": {},
    })
    return {
        "entries.txt": "0400 first\n\n  0216   tail  note \n-2 wrapped\n",
        "indirect.txt": "j 0404 0102\nC 0406 0216\nx 0408 0410\n",
        "indirect_sites.txt": sites,
        "names.json": names,
    }


def random_db(rng, image, size):
    probe = analyze(image, None)
    sites = sorted({
        addr for function in probe.functions.values()
        for addr, insn in function.insns.items() if insn.flow in ("jumpind", "callind")
    })
    sites = sites[:24] or [0x200]

    def addr():
        return rng.randrange(0x100, size - 0x40, 2)

    lines = []
    for site in sites:
        kind = rng.choice(("table", "table", "list", "const", "spec", "range", "field", "open"))
        if kind == "table":
            table_kind = rng.choice(("bra", "long", "woff", "uwoff"))
            lines.append(
                f"table {site:06X} {table_kind} {addr():06X} {rng.choice((2, 4, 6, 8))} "
                f"{rng.randrange(1, 6)} {rng.choice(('limit', 'next', 'peer'))}@{addr():06X}"
            )
        elif kind == "list":
            lines.append(f"list {site:06X} {addr():06X} 4 {rng.randrange(1, 4)} term@{addr():06X}")
        elif kind == "const":
            lines.append(f"const {site:06X} {addr():06X} writer@{addr():06X}")
        elif kind == "spec":
            lines.append(f"spec {site:06X} {addr():06X} one-past-end from@{addr():06X}")
        elif kind == "range":
            start = addr()
            lines.append(f"range {site:06X} {start:06X} {start + rng.randrange(0, 12, 2):06X} irq@0100")
        elif kind == "field":
            lines.append(f"field {site:06X} {rng.choice(('open', 'closed'))} abs:FF0000")
        else:
            lines.append(f"open {site:06X} unknown writers")
    entries = "".join(f"{addr():06X} random\n" for _ in range(4))
    edges = "".join(
        f"{rng.choice('jcJx')} {rng.choice(sites):06X} {addr():06X}\n" for _ in range(6)
    )
    names = json.dumps({"functions": {f"{addr():06X}": f"n{index}" for index in range(3)}})
    return {
        "entries.txt": entries,
        "indirect.txt": edges,
        "indirect_sites.txt": "\n".join(lines) + "\n",
        "names.json": names,
    }


SITE_LINES = [
    "table 100 bra 200 4 2 limit@300",
    "table 100 bra 200 4 2",
    "table zz bra 200 4 2 limit@300",
    "table 100 jmp 200 4 2 limit@300",
    "table 100 bra 2g0 4 2 limit@300",
    "table 100 bra 200 x 2 limit@300",
    "table 100 bra 200 4 0x2 limit@300",
    "table 100 bra 200 3 2 limit@300",
    "table 100 bra 200 4 4097 limit@300",
    "table 100 bra 200 4 99999999999999999999999 limit@300",
    "table 100 bra 200 4 2 because@300",
    "table 100 bra 200 4 2 limit",
    "table 100 bra 200 4 2 limit@",
    "table 100 bra 200 4 2 limit@300,zz",
    "table 100 bra 200 4 2 limit@300 via@q",
    "table 100 bra 200 4 2 limit@300 vio@400",
    "table 100 bra 200 4 2 bytes@300,1,4,2 via@500",
    "table 100 bra 200 +4 2_0 limit@300",
    "table 100 woff 200 2 1 next@-1",
    "table 0x100 uwoff -0X200 8 4096 peer@1_0",
    "table 100 bra 200 4 2 limit@\u0661\u0660\u0660",
    "table\u00a0100 bra 200 4 2 limit@300",
    "table 100 bra 200 4 2 limit@" + "x" * 300,
    "list 100 200 4 3 term@300",
    "list 100 200 4 3",
    "list 100 zz 4 3 term@q",
    "list 100 zz 4 3 term@300",
    "list 100 200 x 3 term@300",
    "list 100 200 -4 -3 term@300 via@1",
    "walk 100 call interp@200 S:300",
    "walk 100 obj:+24 interp@200 M:300:2,B:400,S:500",
    "walk 100 jump interp@200 S:300",
    "walk qq call interp@zz S:300",
    "walk qq call interp@200 S:300",
    "walk 100 call interp@200 X:300",
    "walk 100 call interp@200 M:300:x",
    "walk 100 call interp@200 M:300:" + "1" * 4301,
    "walk 100 call interp@200 M:300",
    "walk 100 call interp@200 S:300:1",
    "walk 100 call interp@200 S:zz",
    "walk 100 call inter@200 S:300",
    "range 100 200 300 irq@400",
    "range 100 200 300",
    "range 100 2x0 3y0 irq@4",
    "range 100 200 300 irq@",
    "field 100 open abs:FF0000",
    "field 100 shut abs:FF0000",
    "field 1z0 open abs:FF0000",
    "const 100 200 writer@300",
    "const 100 200 writer@300+10,400",
    "const 100 200 wrote@300",
    "const 100 200 writer@300+zz",
    "const 100 200 writer@3z0+10",
    "const 100 2q0 writer@3z0",
    "const 100 200",
    "spec - 200 rule from@300",
    "spec 100 200 rule from@300,310",
    "spec 100 200 rule",
    "spec 100 200 rule fro@300",
    "spec 1z0 200 rule from@300",
    "open 100 because reasons",
    "open 100",
    "open 1z0 why",
    "sibling 100 200 -- why",
    "sibling 100 200",
    "sibling 100 200 --  ",
    "sibling 1q0 2q0 -- why",
    "beyond 100 5 200 writer@300",
    "beyond 100 5 crash domain@300",
    "beyond 100 -1F crash sibling@300,302",
    "beyond 100 z 200 writer@300",
    "beyond 100 5 200 other@300",
    "beyond 100 5 200 writer",
    "beyond 100 5 2z0 writer@300",
    "beyond 100 5 200",
    "domain 100 0-3,7 -- why",
    "domain 100 0-3",
    "domain 100 0-z -- why",
    "domain 1z0 0-3 -- why",
    "domain 100 -5 -- w",
    "domain 100 5-3 -- w",
    "noise 100 200 why",
    "noise 100 200 -- why",
    "noise 100 200",
    "noise 1z0 2z0 w",
    "noise 100 2z0 w",
    "bogus 100",
    "TABLE 100",
    "tabl\u00e9 1",
    "unknown\x00rec 1",
    "x\u200b 1",
    "# comment only",
    "   ",
    "table 100 bra 200 4 2 limit@300 # trailing",
    "  -- note only",
    "table 100 bra 200 4 2 limit@300 -- a note  ",
    "open 100 why -- ",
    "open 100 why --  spaced note ",
]

MULTILINE_SITES = [
    "table 100 bra 200 4 2 limit@300\r\nfield 1 open x\rbogus\n",
    "open 1 a\x0bopen 2 b\x0copen 3 c\x1cbogus 4",
    "open 1 a\x1dopen 2 b\x1eopen 3 c\x85open 4\u2028open 5\u2029nope",
    "open 1 a\n\nopen 1 b\nfield 1 hand x\nfield 1 closed y\nnoise 5 6 x\nnoise 5 7 y\nnoise 5 6 z\n",
    "\n".join(line for line in SITE_LINES if not line.startswith(("bogus", "TABLE", "tabl", "unknown", "x\u200b"))),
]

ENTRY_TEXTS = [
    "zz note\n",
    "  \t\n00200 a\nG00 x\n",
    "0x200\n-1 neg\n1_000 u\n\u0661\u0660 arabic\n200   two  words  \n",
    "123456789ABCDEF0123 big\n",
    "\ufeff200 bom\n",
    "200\r\n300\r400\x0b500\x1c600\n",
    "200 a\n200 b\n",
]

EDGE_TEXTS = [
    "j 200\n",
    "J 200 zz\n",
    "x 200 300 extra\n",
    "C 0x200 -4\nj 200 300\nj 200 300\n",
    "\n\n c 200\n",
]

NAME_TEXTS = [
    "",
    "[]",
    '{"functions": []}',
    '{"functions": {"zz": "a"}}',
    '{"functions": {"200": 5, "0x200": "dup", "1_0": 1.5, "20": [1, {"a": null}]}}',
    '{"functions": null}',
    '{"functions": {"200": "a"}',
    '\ufeff{}',
    '{"functions": {"200": "\\u00e9\\ud83d\\ude00 x\\n\\t\\"q\\\\"}, "ram": {}}',
    '{"functions": {}} extra',
    '"str"',
    '{"functions": {"200": "a", "200": "b"}}',
    "NaN",
    "1",
    "true",
    '{"ram": {}}',
    '{"functions": {"' + "1" * 30 + '": "huge"}}',
    '{"functions": {" 2_0_0 ": "spaced"}}',
]

JSON_TEXTS = [
    "", " ", "{", '{"a"', '{"a":', '{"a":1', '{"a":1,', '{"a":1,}', "[1,]", "[1 2]",
    '"abc', '"a\x01"', '"a\\q"', '"\\u12"', '"\\ud800\\u12"', "{1:2}", "[", "nul", "-",
    "-a", "1.", "1e", "01", "{} x", "\ufeff{}", '["a\\', '{"a" 1}', '"\\', "[1,\n  ",
    '{"a":1 "b":2}', "-Infinity", "[NaN,Infinity]", '{"a":}', '\n\n  {"x":[1,2,\n x]}',
    '["\\u00e9\\ud83d\\ude00"]', "1.5e3", "-0", "[1.0,1e400,-1e-400,123456789012345678901234567890]",
    "[1e16, 1e15, 0.0001, 0.00001, 1.5e300, 123.456, -2.5e-7, 5e-324, 1.7976931348623157e308]",
    '"\\u00"', '"\\uZZZZ"', '"\\ud83d\\u"', '"\\ud83d\\ude0"', "tru", "falsey",
    "[1,,2]", "[,]", '{"a":1,,}', "{,}", '{"a"\n:\t1 , "b" : [ ] }', "\t[ ]\r\n", "1" * 4301,
    "-" + "1" * 4300, '"\\/\\b\\f\\n\\r\\t"', '"\x7f\u0080\u2028"', "Infinityx", "-Infinit",
]

DEFERRAL_TEXTS = [
    "", "000100\n", "000100\n000200\n", "000100", "00010\n", "00010G\n", "000100\n000100\n",
    "000200\n000100\n", "000100\r\n", "0001000\n", "abcdef\n", "\n", "\u00c0BCDEF\n",
    "000100\n\n", "FFFFFF\n",
]

SYNC_TEXTS = [
    None, "", "0C8DC0 hand sync=\n", "0044AE hand sync=0044B0,0044C0,,\n# c x y\n",
    "zz a sync=1\n", "100 a sync=zz\n", "100 a b c\n", "100 a xxxxx1,2\r\n200 b sync=3\r",
    "100 a sync=-1\n", "FFEA70 ram_FFEA70\n", "100 a sync=1\n200 b sync=1\n",
]


def deferral_functions():
    def insn(address, writes_sr=False, hardware="no"):
        return {"address": address, "writes_sr": writes_sr, "hardware": hardware}

    return [
        {
            "address": 0x100, "ram": False,
            "instructions": [insn(0x100), insn(0x102), insn(0x104, True), insn(0x106), insn(0x108, hardware="yes"),
                             insn(0x10A), insn(0x10C, hardware="unknown")],
            "edges": [{"from": 0x104, "to": 0x106, "kind": "fall"},
                      {"from": 0x104, "to": 0x10A, "kind": "branch"},
                      {"from": 0x100, "to": 0x102, "kind": "fall"}],
            "exits": [{"site": 0x10A, "kind": "rte"}, {"site": 0x10C, "kind": "tail", "target": 0x200}],
        },
        {
            "address": 0x200, "ram": False,
            "instructions": [insn(0x200), insn(0x202), insn(0x204), insn(0x206), insn(0x208)],
            "edges": [],
            "exits": [{"site": 0x202, "kind": "rtr"}, {"site": 0x204, "kind": "trap"},
                      {"site": 0x206, "kind": "stop"}, {"site": 0x208, "kind": "rts"}],
        },
        {
            "address": 0x300, "ram": False,
            "instructions": [insn(0x300), insn(0x202), insn(0x302)],
            "edges": [], "exits": [],
        },
        {
            "address": 0xFF9000, "ram": True,
            "instructions": [insn(0xFF9000), insn(0xFF9002)],
            "edges": [], "exits": [],
        },
        {
            "address": 0x400, "ram": False,
            "instructions": [insn(0x400), insn(0x402), insn(0x402), insn(0x100)],
            "edges": [], "exits": [{"site": 0x402, "kind": "rte"}],
        },
    ]


# ---------------------------------------------------------------- cases

class Cases:
    def __init__(self, work):
        self.work = work
        self.items = []

    def add(self, label, case):
        self.items.append((label, case))

    def directory(self, name):
        path = self.work / name
        path.mkdir(parents=True, exist_ok=True)
        return path


def self_test_cases(cases):
    captured = []
    real = analyze_tool.analyze

    def capture(image, db_dir=None):
        index = len(captured)
        directory = cases.directory(f"selftest{index}")
        segments = []
        for number, segment in enumerate(image.segments):
            path = directory / f"segment{number}.bin"
            path.write_bytes(segment.data)
            segments.append([segment.base, str(path), segment.name])
        db = None
        if db_dir is not None:
            db = directory / "db"
            shutil.copytree(db_dir, db)
            db = str(db)
        captured.append({"op": "analyze", "segments": segments, "db": db})
        return real(image, db_dir)

    analyze_tool.analyze = capture
    bed = analyze_tool._TestBed()
    try:
        for _, test in analyze_tool._self_tests(bed):
            try:
                test()
            except Exception:
                pass
    finally:
        bed.close()
        analyze_tool.analyze = real
    for index, case in enumerate(captured):
        cases.add(f"selftest{index}", case)
    return len(captured)


def image_case(cases, name, rom, segments):
    directory = cases.directory(name)
    rom_path = directory / "rom.bin"
    rom_path.write_bytes(rom)
    listed = []
    for base, data, segment_name in segments:
        path = directory / f"{segment_name}.bin"
        path.write_bytes(data)
        listed.append([base, str(path), segment_name])
    return {"rom": str(rom_path), "segments": listed}


def synthetic_cases(cases):
    count = 0
    rom, ram, interp = crafted_rom(7)
    base = image_case(cases, "crafted", rom, [(0xFF8000, ram, "ram")])
    good = crafted_db(interp)
    db = write_db(cases.work / "crafted" / "db", good)
    cases.add("crafted", dict(base, op="analyze", db=db))
    cases.add("crafted-no-db", dict(base, op="analyze", db=None))
    cases.add("crafted-missing-files", dict(base, op="analyze", db=str(cases.directory("crafted/empty-db"))))
    count += 3
    image = build_image(base)
    saved = cases.work / "crafted" / "analysis.json"
    analyze(image, db).save(str(saved))
    cases.add("crafted-load", dict(base, op="load", path=str(saved)))
    count += 1
    for seed in RANDOM_SEEDS:
        rom, ram = random_rom(seed)
        name = f"random{seed}"
        base = image_case(cases, name, rom, [(0xFF8000, ram, "ram")])
        rng = random.Random(seed * 7919)
        files = random_db(rng, build_image(base), len(rom))
        db = write_db(cases.work / name / "db", files)
        cases.add(name, dict(base, op="analyze", db=db))
        count += 1
    return count, good, interp


def error_cases(cases, good):
    rom, ram, _ = crafted_rom(7)
    base = image_case(cases, "errors", rom, [(0xFF8000, ram, "ram")])
    variants = []
    variants.extend(("entries.txt", text) for text in ENTRY_TEXTS)
    variants.extend(("indirect.txt", text) for text in EDGE_TEXTS)
    variants.extend(("names.json", text) for text in NAME_TEXTS)
    analysis_time = [
        "table 0200 long 3FFE 4 2 limit@0300",
        "table 0200 woff 3FFE 2 2 limit@0300",
        "table 0200 uwoff 3FFE 2 2 limit@0300",
        "table 0200 bra 3FFE 2 2 limit@0300",
        "list 0200 3FFC 4 2 term@0300",
        "list 0200 3FFC 4 0 term@0300",
        "walk 0200 call interp@0FFE S:1100",
        "walk 0200 call interp@1000 B:3FFE",
        "walk 0200 call interp@1000 B:3FFC",
        "walk 0200 call interp@1000 M:3FFE:1",
        "walk 0200 call interp@1000 M:1300:0,S:5000",
        "range 0200 0200 0204 irq@0100",
        "spec 0200 9000 one-past-end from@0300",
        "table 0200 bra 0200 4 2 limit@0300\nwalk 0200 obj:+24 interp@1000 S:1100",
        SITE_LINES[2],
        "\n" * 5 + SITE_LINES[10],
    ]
    variants.extend(("indirect_sites.txt", text + "\n") for text in analysis_time)
    for index, (name, text) in enumerate(variants):
        files = dict(good)
        files[name] = text
        db = write_db(cases.work / "errors" / f"db{index}", files)
        cases.add(f"error{index}-{name}", dict(base, op="analyze", db=db))
    for index, text in enumerate(SITE_LINES + MULTILINE_SITES):
        cases.add(f"sites{index}", {"op": "sites", "text": text, "path": "db/indirect_sites.txt"})
    return len(variants) + len(SITE_LINES) + len(MULTILINE_SITES)


def library_cases(cases):
    for index, text in enumerate(JSON_TEXTS + NAME_TEXTS):
        cases.add(f"json{index}", {"op": "json", "text": text})
    for index, text in enumerate(DEFERRAL_TEXTS):
        cases.add(f"deferral_parse{index}", {"op": "deferral_parse", "text": text, "origin": "build/gen/deferred.txt"})
    for index, addresses in enumerate(([], [3, 1, 2], [0xFFFFFF, 0], [0x1000000, -5])):
        cases.add(f"deferral_format{index}", {"op": "deferral_format", "addresses": addresses})
    for index, text in enumerate(SYNC_TEXTS):
        cases.add(f"sync_points{index}", {"op": "sync_points", "text": text})
    path = cases.work / "deferral_functions.json"
    path.write_text(json.dumps({"functions": deferral_functions()}), encoding="utf-8")
    addresses = sorted({
        insn["address"] for function in deferral_functions() for insn in function["instructions"]
    })
    checks = [[address] for address in addresses] + [
        [], [0x500], [0x102, 0x106], [0x102, 0x100], [0x106, 0x102], [0x302, 0x202], [0x102, 0x102],
    ]
    cases.add("deferral_check_pairs", {
        "op": "deferral_check", "functions": str(path), "checks": checks,
        "sync_pairs": [[0x102, 0x100], [0x302, 0x300], [0x102, 0x101]],
    })
    cases.add("deferral_check_text", {
        "op": "deferral_check", "functions": str(path), "checks": checks,
        "sync_text": "000100 hand_100 sync=106\n000300 x sync=302,FFFFFF\n",
    })
    cases.add("deferral_check_bad_sync", {
        "op": "deferral_check", "functions": str(path), "checks": checks,
        "sync_text": "000100 hand_100 sync=1z\n",
    })
    broken = cases.work / "deferral_broken.json"
    broken.write_text(json.dumps({"functions": [{"address": 1, "ram": False}]}), encoding="utf-8")
    return len(JSON_TEXTS) + len(NAME_TEXTS) + len(DEFERRAL_TEXTS) + 4 + len(SYNC_TEXTS) + 3


def rom_cases(cases, rom):
    sys.path.insert(0, str(ROOT / "tools"))
    import translate

    segment = [RAM_CODE_BASE, str(RAM_CODE), "ff9000"]
    base = {"rom": str(rom), "segments": [segment]}
    cases.add("game", dict(base, op="analyze", db=str(DB)))
    temporary = []
    for label, no_hand in (("game-replacements", False), ("game-no-hand", True)):
        image = build_image(base)
        replacements = translate.read_replacements(str(REPLACEMENTS), image, no_hand)
        prepared, temp = translate.prepare_db(str(DB), image, replacements)
        if temp is not None:
            temporary.append(temp)
        cases.add(label, dict(base, op="analyze", db=prepared))
    saved = cases.work / "game_analysis.json"
    analyze(build_image(base), str(DB)).save(str(saved))
    cases.add("game-load", dict(base, op="load", path=str(saved)))
    cases.add("game-deferred", {
        "op": "deferral_parse", "text": DEFERRED.read_text(encoding="ascii"),
        "origin": "build/gen/deferred.txt",
    })
    with open(FUNCTIONS_JSON, "r", encoding="utf-8") as handle:
        functions = json.load(handle)["functions"]
    every = sorted({insn["address"] for function in functions for insn in function["instructions"]})
    owners = {}
    for function in functions:
        for insn in function["instructions"]:
            owners.setdefault(insn["address"], []).append(function["address"])
    picks = set(every[::max(1, len(every) // 60)])
    picks.update(sorted(function["address"] for function in functions)[:5])
    picks.update([i["address"] for f in functions for i in f["instructions"] if i["writes_sr"]][:5])
    picks.update([i["address"] for f in functions for i in f["instructions"] if i["hardware"] == "yes"][:5])
    picks.update([e["site"] for f in functions for e in f["exits"] if e["kind"] in deferral.REFUSED_EXIT_KINDS][:8])
    picks.update([e["to"] for f in functions for e in f["edges"] if e["kind"] == "fall"
                  and any(i["address"] == e["from"] and i["writes_sr"] for i in f["instructions"])][:5])
    picks.update([i["address"] for f in functions if f["ram"] for i in f["instructions"]][:5])
    picks.update([address for address, found in owners.items() if len(found) > 1][:5])
    picks.update([1, 3, 0xFFFFFF])
    checks = [[address] for address in sorted(picks)]
    checks.append(deferral.parse_set(DEFERRED.read_text(encoding="ascii"), "deferred"))
    checks.append(sorted(picks)[:20])
    cases.add("game-deferral-check", {
        "op": "deferral_check", "functions": str(FUNCTIONS_JSON), "checks": checks,
        "sync_text": REPLACEMENTS.read_text(encoding="utf-8"),
    })
    return 6, temporary


# ---------------------------------------------------------------- comparison

def json_difference(expected, actual):
    try:
        left = json.loads(expected)
        right = json.loads(actual)
    except ValueError:
        return "json-unparsable"
    if not isinstance(left, dict) or not isinstance(right, dict):
        return "json-type"
    if list(left) != list(right):
        return "json-keys"
    for key in left:
        if left[key] == right[key]:
            continue
        if key == "functions":
            for index, (a, b) in enumerate(zip(left[key], right[key])):
                if a != b:
                    field = next((name for name in a if a.get(name) != b.get(name)), "keys")
                    return f"json functions[{index}] entry={a.get('entry')} field={field}"
            return f"json functions count {len(left[key])} != {len(right[key])}"
        if key == "problems":
            field = next((name for name in left[key] if left[key][name] != right[key].get(name)), "keys")
            return f"json problems.{field}"
        return f"json {key}"
    return "json-order-or-format"


def first_difference(expected, actual):
    for number, (left, right) in enumerate(zip(expected, actual), 1):
        if left == right:
            continue
        if number == 1 and left.startswith("{"):
            return f"line=1 {json_difference(left, right)}"
        tokens = left.split(" ", 3)
        where = " ".join(tokens[:2]) if tokens[0] in ("function", "insn", "table", "sdb") else tokens[0]
        if tokens[0] == "sdb" and len(tokens) > 2:
            where = " ".join(tokens[:3])
        return f"line={number} at={where}"
    return f"lines {len(expected)} != {len(actual)}"


def build_dump():
    result = subprocess.run(
        ["cargo", "build", "--release", "--quiet", "-p", "m68k-analysis", "--bin", "m68k-analysis-dump"],
        cwd=TRANSLATOR, check=False,
    )
    return result.returncode == 0 and DUMP.exists()


def run_rust(cases):
    payload = "".join(json.dumps(case) + "\n" for _, case in cases.items)
    result = subprocess.run([str(DUMP)], input=payload, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        return None, f"m68k-analysis-dump exited {result.returncode}: {result.stderr.strip()[:200]}"
    outputs = []
    current = []
    for line in result.stdout.split("\n"):
        if line == "@@END":
            outputs.append(current)
            current = []
        else:
            current.append(line)
    return outputs, None


def compare(cases):
    rust, problem = run_rust(cases)
    if problem:
        return 0, 0, [problem]
    if len(rust) != len(cases.items):
        return 0, 0, [f"Rust answered {len(rust)} of {len(cases.items)} cases"]
    mismatches = 0
    lines = 0
    errors = 0
    problems = []
    for (label, case), actual in zip(cases.items, rust):
        expected = python_case(case, cases.work)
        lines += len(expected)
        errors += sum(1 for line in expected if line.startswith("ERROR ") or " ERROR " in line)
        if label.startswith("game") and case["op"] in ("analyze", "load"):
            stats = [line.split()[1:] for line in expected if line.startswith("stats ")]
            if not stats:
                problems.append(f"case={label} produced no analysis")
            else:
                functions, instructions, duplicated = stats[0]
                tables = sum(1 for line in expected if line.startswith("table "))
                print(f"{label}: functions={functions} instructions={instructions} "
                      f"duplicated={duplicated} tables={tables} lines={len(expected)}")
        if expected != actual:
            mismatches += 1
            if mismatches <= MAX_REPORTED:
                print(f"mismatch case={label} {first_difference(expected, actual)}")
    print(f"cases={len(cases.items)} lines={lines} error_lines={errors}")
    return mismatches, lines, problems


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--no-rom", action="store_true", help="run only the ROM-free cases")
    parser.add_argument("--rom", type=Path, default=ROM, help="the game ROM (default rom/ristar.md)")
    arguments = parser.parse_args()
    rom = arguments.rom.resolve()
    started = time.monotonic()
    if not build_dump():
        print(f"FAIL: {NAME} cargo build of m68k-analysis-dump failed")
        return 1
    if not arguments.no_rom:
        for path in (rom, RAM_CODE, FUNCTIONS_JSON, DEFERRED):
            if not path.exists():
                print(f"FAIL: {NAME} missing {path} (use --no-rom without it)")
                return 1
    work = Path(tempfile.mkdtemp(prefix="check-m68k-analysis-"))
    temporary = []
    try:
        cases = Cases(work)
        selftests = self_test_cases(cases)
        synthetic, good, _ = synthetic_cases(cases)
        broken = error_cases(cases, good)
        library = library_cases(cases)
        game = 0
        if not arguments.no_rom:
            game, temporary = rom_cases(cases, rom)
        print(
            f"selftest={selftests} synthetic={synthetic} error_inputs={broken} "
            f"library={library} game={game}"
        )
        mismatches, lines, problems = compare(cases)
    finally:
        shutil.rmtree(work, ignore_errors=True)
        for path in temporary:
            shutil.rmtree(path, ignore_errors=True)
    print(f"time={time.monotonic() - started:.1f}s")
    if problems:
        print(f"FAIL: {NAME} {problems[0]}")
        return 1
    if mismatches:
        print(f"FAIL: {NAME} mismatches={mismatches} cases={len(cases.items)}")
        return 1
    print(f"PASS: {NAME} cases={len(cases.items)} lines={lines}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
