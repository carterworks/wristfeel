#!/usr/bin/env python3
"""Report the hand-decompilation progress and hand out the next functions.

    python3 tools/worklist.py summary --rom rom/ristar.md --db db \
        --segment FF9000:build/gen/ramcode_ff9000.bin:ff9000 \
        --replacements src/game/replacements.txt --claims db/claims.txt \
        --coverage build/ref/idle --coverage build/ref/level1

A function counts as hand-decompiled when its entry is listed in the
replacements file.  An instruction that two functions both contain is
hand-decompiled only when every function containing it is, so the shared tails
of the analysis can never inflate the metric.  A claim records which worker
owns a function while it is being decompiled:

    00044B0 alice 2026-12-09

"replacements outside the image" are hand-written stand-ins for code that only
exists in RAM on the real machine (the FFEA70 hint trampoline); they are
listed, never counted as decompiled functions.
"""

import argparse
import datetime
import json
import os
import re
import shutil
import sys
import tempfile

try:
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from m68k.analysis import analyze
    from m68k.image import Image, mask
    from translate import prepare_db, read_replacements
except Exception as error:
    print("FAIL: worklist (cannot import tools: %s)" % error)
    sys.exit(1)

HARDWARE_START = 0xA00000
HARDWARE_END = 0xDFFFFF
ORDERS = ("easy", "hot", "size")
DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
CALL_FLOWS = ("call", "callind")
INDIRECT_FLOWS = ("jumpind", "callind")
SR_WRITE_OPS = frozenset({
    "move_to_sr", "ori_sr", "andi_sr", "eori_sr", "rte",
})
FORBIDDEN_OPS = frozenset({"rte", "rtr", "trap", "stop"})
NONRETURNING_OPS = frozenset({"trap", "stop", "reset", "illegal"})
RETURN_FLOWS = frozenset({"ret", "rte"})


class WorklistError(Exception):
    pass


class Claim:
    __slots__ = ("addr", "who", "date")

    def __init__(self, addr, who, date):
        self.addr = addr
        self.who = who
        self.date = date


class Entry:
    __slots__ = (
        "addr", "name", "insns", "bytes", "callers", "calls", "indirect",
        "hardware", "executed", "executed_insns", "shared", "returns",
        "sr_write", "ram", "forbidden", "eligible",
    )


def _read_lines(path):
    try:
        with open(path, "r", encoding="utf-8") as handle:
            return handle.read().splitlines()
    except FileNotFoundError:
        return []


def read_claims(path):
    claims = []
    seen = set()
    for number, line in enumerate(_read_lines(path), 1):
        if not line.strip():
            continue
        fields = line.split()
        if len(fields) != 3:
            raise WorklistError(
                "%s:%d: expected ADDRESS WHO YYYY-MM-DD" % (path, number)
            )
        try:
            addr = mask(int(fields[0], 16))
        except ValueError:
            raise WorklistError("%s:%d: invalid address" % (path, number))
        if not DATE_RE.match(fields[2]):
            raise WorklistError("%s:%d: invalid date" % (path, number))
        if addr in seen:
            raise WorklistError(
                "%s:%d: %06X is claimed twice" % (path, number, addr)
            )
        seen.add(addr)
        claims.append(Claim(addr, fields[1], fields[2]))
    return claims


def write_claims(path, claims):
    directory = os.path.dirname(os.path.abspath(path))
    os.makedirs(directory, exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as handle:
        for claim in claims:
            handle.write("%06X %s %s\n" % (claim.addr, claim.who, claim.date))
    os.replace(tmp, path)


def read_coverage(run_dirs):
    covered = set()
    for run_dir in run_dirs:
        path = os.path.join(run_dir, "coverage.bin")
        try:
            with open(path, "rb") as handle:
                data = handle.read()
        except FileNotFoundError:
            continue
        for addr, count in enumerate(data):
            if count:
                covered.add(addr)
    return covered


def read_functions(path):
    if not path:
        return {}
    try:
        with open(path, "r", encoding="utf-8") as handle:
            data = json.load(handle)
    except FileNotFoundError:
        return {}
    except ValueError as error:
        raise WorklistError("%s: %s" % (path, error))
    return {item["address"]: item for item in data.get("functions", ())}


class Worklist:
    def __init__(self, analysis, image, replacements, claims, covered,
                 claims_path, functions=None):
        self.analysis = analysis
        self.image = image
        self.replacements = dict(replacements)
        self.functions = dict(functions or {})
        self.claims = list(claims)
        self.claims_path = claims_path
        self.covered = covered
        self.claim_at = {}
        for claim in self.claims:
            self.claim_at.setdefault(claim.addr, claim)
        self.owners = {}
        for entry, function in analysis.functions.items():
            for addr in function.insn_lengths:
                self.owners.setdefault(addr, []).append(entry)
        self.callers = {}
        self.tail_callers = {}
        for entry, function in analysis.functions.items():
            for target in function.calls:
                if target in analysis.functions:
                    self.callers.setdefault(target, set()).add(entry)
            for target in function.tail_calls:
                if target in analysis.functions:
                    self.tail_callers.setdefault(target, set()).add(entry)
        self._records = {}

    def hand_entries(self):
        return {entry for entry in self.analysis.functions
                if entry in self.replacements}

    def _hardware(self, insn):
        for operand in (insn.src, insn.dst):
            if operand is None:
                continue
            if operand.mode in ("absw", "absl"):
                value = mask(operand.value)
                if HARDWARE_START <= value <= HARDWARE_END:
                    return True
        return False

    def _returns(self, function):
        """True when every instruction can reach a return or a tail call.

        A tail call or a call whose continuation is another entry is a
        returning end (the callee is assumed to return); so is an indirect
        jump with at least one resolved entry target.  Trap, STOP, RESET and
        an indirect jump with no known target are not.  A loop with no
        returning exit therefore makes the function ineligible, while a
        counted loop that can reach its return does not.
        """
        insns = function.insns
        successors = {}
        returns = set()
        for addr, insn in insns.items():
            flow = insn.flow
            next_addr = addr + insn.length
            succ = []
            if insn.op in NONRETURNING_OPS:
                successors[addr] = succ
                continue
            if flow == "next":
                if next_addr in insns:
                    succ.append(next_addr)
                elif self._known_entry(next_addr):
                    returns.add(addr)
            elif flow == "cond":
                if next_addr in insns:
                    succ.append(next_addr)
                target = mask(insn.target)
                if target in insns:
                    succ.append(target)
                elif self._known_entry(target):
                    returns.add(addr)
            elif flow == "jump":
                target = mask(insn.target)
                if target in insns:
                    succ.append(target)
                elif self._known_entry(target):
                    returns.add(addr)
            elif flow in CALL_FLOWS:
                if next_addr in insns:
                    succ.append(next_addr)
                elif self._known_entry(next_addr):
                    returns.add(addr)
            elif flow in RETURN_FLOWS:
                returns.add(addr)
            elif flow == "jumpind":
                targets = self.analysis._indirect_targets(addr, "j")
                for target in targets:
                    if target in insns:
                        succ.append(target)
                    elif self._known_entry(target):
                        returns.add(addr)
            successors[addr] = succ
        reverse = {addr: [] for addr in insns}
        for addr, targets in successors.items():
            for target in targets:
                reverse.setdefault(target, []).append(addr)
        can_return = set(returns)
        stack = list(returns)
        while stack:
            node = stack.pop()
            for source in reverse.get(node, ()):
                if source not in can_return:
                    can_return.add(source)
                    stack.append(source)
        return set(insns) <= can_return

    def _known_entry(self, addr):
        return (
            addr in self.analysis.functions
            or addr in self.replacements
        )

    def record(self, entry):
        cached = self._records.get(entry)
        if cached is not None:
            return cached
        function = self.analysis.functions[entry]
        item = Entry()
        item.addr = entry
        item.name = function.name
        item.insns = len(function.insn_lengths)
        item.bytes = sum(function.insn_lengths.values())
        item.calls = 0
        item.indirect = 0
        item.hardware = 0
        item.executed = 0
        item.executed_insns = 0
        item.sr_write = 0
        item.forbidden = ()
        forbidden = set()
        others = set()
        for addr, insn in function.insns.items():
            if insn.flow in CALL_FLOWS:
                item.calls += 1
            if insn.flow in INDIRECT_FLOWS:
                item.indirect = 1
            if self._hardware(insn):
                item.hardware = 1
            if insn.op in SR_WRITE_OPS:
                item.sr_write = 1
            if insn.op in FORBIDDEN_OPS:
                forbidden.add(insn.op)
            if addr in self.covered:
                item.executed = 1
                item.executed_insns += 1
            for owner in self.owners.get(addr, ()):
                if owner != entry:
                    others.add(owner)
        item.shared = len(others)
        segment = self.image.segment_of(entry)
        item.ram = 1 if segment is not None and segment.base != 0 else 0
        item.returns = 1 if self._returns(function) else 0
        item.forbidden = tuple(sorted(forbidden))
        item.eligible = 1 if (
            item.executed
            and not item.shared
            and not item.ram
            and not item.sr_write
            and not item.forbidden
            and item.returns
        ) else 0
        item.callers = len(
            self.callers.get(entry, set()) | self.tail_callers.get(entry, set())
        )
        self._records[entry] = item
        return item

    def eligibility(self, entry):
        item = self.record(entry)
        reasons = []
        if not item.executed:
            reasons.append("not executed in a movie")
        if item.shared:
            reasons.append("shared by %d other function(s)" % item.shared)
        if item.ram:
            reasons.append("in a RAM segment")
        if item.sr_write:
            reasons.append("writes SR")
        for op in item.forbidden:
            reasons.append("contains %s" % op.upper())
        if not item.returns:
            reasons.append("does not return")
        return bool(item.eligible), reasons

    def _format(self, item):
        return (
            "%06X %s insns=%d bytes=%d callers=%d calls=%d indirect=%d "
            "hardware=%d executed=%d shared=%d"
            % (
                item.addr, item.name, item.insns, item.bytes, item.callers,
                item.calls, item.indirect, item.hardware, item.executed,
                item.shared,
            )
        )

    def _byte_split(self):
        hand = self.hand_entries()
        total = 0
        hand_bytes = 0
        for addr, owners in self.owners.items():
            length = self.analysis.functions[owners[0]].insn_lengths[addr]
            total += length
            if all(entry in hand for entry in owners):
                hand_bytes += length
        return total, hand_bytes

    def summary(self):
        functions = len(self.analysis.functions)
        hand = len(self.hand_entries())
        total_bytes, hand_bytes = self._byte_split()
        outside = sorted(addr for addr in self.replacements
                         if not self.image.contains(addr))
        claimed = sum(
            1 for claim in self.claims
            if claim.addr in self.analysis.functions
            and claim.addr not in self.replacements
        )
        eligible = sum(
            1 for entry in self.analysis.functions
            if self.record(entry).eligible
        )
        function_share = 100.0 * hand / functions if functions else 0.0
        byte_share = 100.0 * hand_bytes / total_bytes if total_bytes else 0.0
        lines = [
            "functions: total=%d hand_decompiled=%d translated=%d"
            % (functions, hand, functions - hand),
            "eligible: %d of %d" % (eligible, functions),
            "code bytes: total=%d hand_decompiled=%d translated=%d"
            % (total_bytes, hand_bytes, total_bytes - hand_bytes),
            "hand_decompiled share: functions=%.2f%% bytes=%.2f%%"
            % (function_share, byte_share),
            "replacements outside the image: %d" % len(outside),
        ]
        for addr in outside:
            lines.append("  %06X %s" % (addr, self.replacements[addr]))
        lines.extend(self._stub_split())
        lines.append("claimed: %d" % claimed)
        return lines

    def _stub_split(self):
        """Review 0005 P8: a one-instruction stub (an rts) is not a
        decompiled function in the sense that matters; count it apart."""
        hand = self.hand_entries()
        counts = {}
        spans = {}
        for entry, function in self.analysis.functions.items():
            kind = "stubs" if len(function.insn_lengths) == 1 else "with_logic"
            groups = ("all", "hand_decompiled") if entry in hand else ("all",)
            for group in groups:
                counts[(group, kind)] = counts.get((group, kind), 0) + 1
                spans.setdefault((group, kind), {}).update(
                    function.insn_lengths)
        lines = []
        for group in ("all", "hand_decompiled"):
            cells = []
            for kind in ("stubs", "with_logic"):
                cells.append("%s=%d (%d bytes)" % (
                    kind, counts.get((group, kind), 0),
                    sum(spans.get((group, kind), {}).values())))
            lines.append("%s functions: %s; a stub is one instruction, a "
                         "shared byte counts once per kind"
                         % (group, " ".join(cells)))
        return lines

    def available(self):
        return [
            entry for entry in self.analysis.functions
            if entry not in self.replacements and entry not in self.claim_at
        ]

    def _sort_key(self, order):
        if order == "hot":
            return lambda item: (
                -item.executed_insns, item.bytes, item.insns, item.addr
            )
        if order == "size":
            return lambda item: (item.bytes, item.insns, item.addr)
        return lambda item: (
            0 if item.executed else 1,
            0 if (item.calls == 0 and not item.indirect and not item.hardware)
            else 1,
            item.bytes,
            item.insns,
            item.addr,
        )

    def next_lines(self, order="easy", limit=20, max_insns=0, stubs=True):
        items = [self.record(entry) for entry in self.available()]
        items = [item for item in items if item.eligible
                 and (not max_insns or item.insns <= max_insns)
                 and (stubs or item.insns > 1)]
        items.sort(key=self._sort_key(order))
        if limit > 0:
            items = items[:limit]
        return [self._format(item) for item in items]

    def _ranges(self, function):
        spans = []
        for addr in sorted(function.insn_lengths):
            end = addr + function.insn_lengths[addr]
            if spans and spans[-1][1] == addr:
                spans[-1][1] = end
            else:
                spans.append([addr, end])
        return spans

    def show(self, addr):
        function = self.analysis.functions.get(addr)
        if function is None:
            raise WorklistError("%06X is not a function" % addr)
        eligible, reasons = self.eligibility(addr)
        lines = [self._format(self.record(addr))]
        if eligible:
            lines.append("eligible: yes")
        else:
            lines.append("eligible: no (%s)" % ", ".join(reasons))
        lines.append("ranges:")
        for start, end in self._ranges(function):
            lines.append("  %06X-%06X" % (start, end))
        lines.append("callers:")
        callers = sorted(
            self.callers.get(addr, set()) | self.tail_callers.get(addr, set())
        )
        for entry in callers:
            lines.append("  %06X %s" % (entry, self.analysis.name_for(entry)))
        if not callers:
            lines.append("  (none)")
        lines.append("callees:")
        for target in function.calls:
            lines.append("  %06X %s" % (target, self.analysis.name_for(target)))
        if not function.calls:
            lines.append("  (none)")
        lines.append("tail calls:")
        for target in function.tail_calls:
            lines.append("  %06X %s" % (target, self.analysis.name_for(target)))
        if not function.tail_calls:
            lines.append("  (none)")
        item = self.functions.get(addr)
        if item is not None:
            lines.append("metadata:")
            lines.append(
                "  range: %06X-%06X bytes=%d"
                % (item["address"], item["end"], item["bytes"])
            )
            lines.append(
                "  hardware: %s writes_sr=%s shared=%d ram=%s"
                % (
                    item["hardware"],
                    "yes" if item["writes_sr"] else "no",
                    item["shared"],
                    "yes" if item["ram"] else "no",
                )
            )
            lines.append("  instructions:")
            for instruction in item["instructions"]:
                detail = "base=%d extra=%s" % (
                    instruction["cost"],
                    "yes" if instruction["extra"] else "no",
                )
                if instruction["extra"]:
                    detail += " max=%s" % (
                        "unbounded"
                        if instruction["max_extra"] is None
                        else instruction["max_extra"]
                    )
                lines.append("    %06X %s" % (instruction["address"], detail))
            lines.append("  edges:")
            for edge in item["edges"]:
                lines.append(
                    "    %06X -> %06X %s"
                    % (edge["from"], edge["to"], edge["kind"])
                )
            if not item["edges"]:
                lines.append("    (none)")
            lines.append("  calls:")
            for call in item["calls"]:
                target = call["target"]
                if isinstance(target, int):
                    target = "%06X" % target
                lines.append(
                    "    %06X -> %s return=%06X"
                    % (call["site"], target, call["return"])
                )
            if not item["calls"]:
                lines.append("    (none)")
            lines.append("  exits:")
            for exit_item in item["exits"]:
                target = exit_item.get("target")
                text = "    %06X %s" % (exit_item["site"], exit_item["kind"])
                if target is not None:
                    text += " %06X" % target
                lines.append(text)
            if not item["exits"]:
                lines.append("    (none)")
        if addr in self.replacements:
            lines.append("status: replaced by %s" % self.replacements[addr])
        elif addr in self.claim_at:
            claim = self.claim_at[addr]
            lines.append("status: claimed by %s on %s" % (claim.who, claim.date))
        else:
            lines.append("status: translated")
        return lines

    def claim(self, addr, who, date):
        if not who or any(char.isspace() for char in who):
            raise WorklistError("who must be one word")
        if not DATE_RE.match(date):
            raise WorklistError("invalid date %r, want YYYY-MM-DD" % date)
        if addr not in self.analysis.functions:
            raise WorklistError("%06X is not a function" % addr)
        if addr in self.replacements:
            raise WorklistError(
                "%06X is already replaced by %s" % (addr, self.replacements[addr])
            )
        existing = self.claim_at.get(addr)
        if existing is not None:
            raise WorklistError(
                "%06X is already claimed by %s on %s"
                % (addr, existing.who, existing.date)
            )
        claim = Claim(addr, who, date)
        self.claims.append(claim)
        self.claim_at[addr] = claim
        write_claims(self.claims_path, self.claims)
        return "claimed %06X %s %s" % (addr, who, date)

    def release(self, addr):
        claim = self.claim_at.pop(addr, None)
        if claim is None:
            raise WorklistError("%06X is not claimed" % addr)
        self.claims = [item for item in self.claims if item.addr != addr]
        write_claims(self.claims_path, self.claims)
        return "released %06X %s" % (addr, claim.who)


def _add_segments(image, specs):
    for spec in specs:
        fields = spec.split(":")
        if len(fields) not in (2, 3):
            raise WorklistError(
                "--segment needs BASE:FILE[:NAME], got %r" % spec
            )
        base = int(fields[0], 16)
        with open(fields[1], "rb") as handle:
            data = handle.read()
        name = fields[2] if len(fields) == 3 else os.path.basename(fields[1])
        image.add_segment(base, data, name)


def _worklist_from_image(image, db_dir, replacements_path, claims_path,
                         coverage_dirs, functions_path=None):
    replacements = read_replacements(replacements_path, image)
    symbols = {addr: item.symbol for addr, item in replacements.items()}
    prepared_db, temp_db = prepare_db(db_dir, image, replacements)
    try:
        analysis = analyze(image, prepared_db)
    finally:
        if temp_db is not None:
            shutil.rmtree(temp_db, ignore_errors=True)
    return Worklist(
        analysis, image, symbols, read_claims(claims_path),
        read_coverage(coverage_dirs), claims_path,
        read_functions(functions_path),
    )


def load(args):
    image = Image.from_rom(args.rom)
    _add_segments(image, args.segment)
    return _worklist_from_image(
        image, args.db, args.replacements, args.claims, args.coverage,
        args.functions,
    )


RTS = b"\x4e\x75"
MOVEQ_D0 = b"\x70\x00"
JMP_A0 = b"\x4e\xd0"


def _bra_w(addr, target):
    displacement = (target - (addr + 2)) & 0xFFFF
    return bytes((0x60, 0x00, displacement >> 8, displacement & 0xFF))


def _jsr(target):
    return b"\x4e\xb9" + target.to_bytes(4, "big")


def _move_word_absolute_d0(value):
    return b"\x30\x39" + value.to_bytes(4, "big")


def _build(chunks, size=0x2000, reset=0x200):
    data = bytearray(b"\x60\xfe" * (size // 2))
    data[0:4] = (0xFFFE00).to_bytes(4, "big")
    data[4:8] = reset.to_bytes(4, "big")
    for offset in range(8, 0x100, 4):
        data[offset:offset + 4] = (0x100).to_bytes(4, "big")
    data[0x100:0x102] = b"\x4e\x73"
    for addr, chunk in chunks.items():
        data[addr:addr + len(chunk)] = chunk
    image = Image()
    image.add_segment(0, bytes(data), "rom")
    return image


class _Bed:
    def __init__(self):
        self.root = tempfile.mkdtemp(prefix="worklist-unit-")
        self.count = 0

    def db(self, entries=()):
        self.count += 1
        path = os.path.join(self.root, "db%d" % self.count)
        os.makedirs(path)
        texts = {
            "entries.txt": "".join("%06X %s\n" % pair for pair in entries),
            "indirect.txt": "",
            "names.json": '{"functions": {}, "ram": {}}\n',
        }
        for name, text in texts.items():
            with open(os.path.join(path, name), "w", encoding="utf-8",
                      newline="\n") as handle:
                handle.write(text)
        return path

    def file(self, name, text):
        self.count += 1
        path = os.path.join(self.root, "%02d-%s" % (self.count, name))
        with open(path, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(text)
        return path

    def coverage(self, name, addresses, size=0x2000):
        self.count += 1
        directory = os.path.join(self.root, "%02d-run-%s" % (self.count, name))
        os.makedirs(directory)
        data = bytearray(size)
        for addr in addresses:
            data[addr] = 1
        with open(os.path.join(directory, "coverage.bin"), "wb") as handle:
            handle.write(data)
        return directory

    def close(self):
        shutil.rmtree(self.root, ignore_errors=True)


def _fields(line):
    head = line.split()
    values = dict(item.split("=") for item in head[2:])
    return head[0], head[1], {key: int(value) for key, value in values.items()}


def _shared_tail_program():
    return _build({
        0x200: _bra_w(0x200, 0x400),
        0x300: _bra_w(0x300, 0x400),
        0x400: MOVEQ_D0 + RTS,
    })


def _orders_program():
    return _build({
        0x200: RTS,
        0x300: _jsr(0x400) + RTS,
        0x400: RTS,
        0x500: _move_word_absolute_d0(0xC00004) + RTS,
        0x600: JMP_A0,
    })


def _eligibility_program():
    image = _build({
        0x200: RTS,
        0x300: b"\x60\xfe",
        0x400: b"\x46\xc0" + RTS,
        0x500: b"\x4e\x40" + RTS,
        0x600: _bra_w(0x600, 0x700),
        0x606: _bra_w(0x606, 0x700),
        0x700: MOVEQ_D0 + RTS,
    })
    image.add_segment(0xFF9000, RTS, "ram")
    return image


def _self_tests(bed):
    def summary_counts_a_shared_tail_once():
        image = _shared_tail_program()
        db = bed.db(entries=[(0x300, "second entry")])
        claims = bed.file("claims.txt", "")
        empty = bed.file("rep-empty.txt", "")
        first = _worklist_from_image(image, db, empty, claims, [])
        lines = first.summary()
        assert lines[0] == "functions: total=3 hand_decompiled=0 translated=3", lines
        assert lines[1] == "eligible: 0 of 3", lines
        assert lines[2] == "code bytes: total=14 hand_decompiled=0 translated=14", lines
        assert lines[3] == "hand_decompiled share: functions=0.00% bytes=0.00%", lines
        assert lines[4] == "replacements outside the image: 0", lines
        assert lines[5].startswith(
            "all functions: stubs=1 (2 bytes) with_logic=2 (12 bytes);"), lines
        assert lines[6].startswith(
            "hand_decompiled functions: stubs=0 (0 bytes) with_logic=0 "
            "(0 bytes);"), lines
        assert lines[7] == "claimed: 0", lines

        one = bed.file("rep-one.txt", "000200 fn_000200 sync=\n")
        second = _worklist_from_image(image, db, one, claims, [])
        lines = second.summary()
        assert lines[0] == "functions: total=3 hand_decompiled=1 translated=2", lines
        assert lines[2] == "code bytes: total=14 hand_decompiled=4 translated=10", lines
        assert lines[3] == "hand_decompiled share: functions=33.33% bytes=28.57%", lines

        both = bed.file(
            "rep-both.txt", "000200 fn_000200 sync=\n000300 fn_000300 sync=\n"
        )
        third = _worklist_from_image(image, db, both, claims, [])
        lines = third.summary()
        assert lines[0] == "functions: total=3 hand_decompiled=2 translated=1", lines
        assert lines[2] == "code bytes: total=14 hand_decompiled=12 translated=2", lines
        assert lines[3] == "hand_decompiled share: functions=66.67% bytes=85.71%", lines

    def replacement_outside_the_image_is_listed():
        image = _shared_tail_program()
        db = bed.db(entries=[(0x300, "second entry")])
        claims = bed.file("claims.txt", "")
        replacements = bed.file(
            "rep-ram.txt",
            "FFEA70 ram_FFEA70\n000200 fn_000200 sync=\n",
        )
        worklist = _worklist_from_image(image, db, replacements, claims, [])
        lines = worklist.summary()
        assert lines[0] == "functions: total=3 hand_decompiled=1 translated=2", lines
        assert lines[4] == "replacements outside the image: 1", lines
        assert lines[5] == "  FFEA70 ram_FFEA70", lines
        assert lines[7].startswith(
            "hand_decompiled functions: stubs=0 (0 bytes) with_logic=1 "
            "(8 bytes);"), lines
        assert lines[8] == "claimed: 0", lines

    def in_image_replacement_needs_a_sync_field():
        image = _shared_tail_program()
        db = bed.db(entries=[(0x300, "second entry")])
        claims = bed.file("claims.txt", "")
        replacements = bed.file("rep-bad.txt", "000200 fn_000200\n")
        try:
            _worklist_from_image(image, db, replacements, claims, [])
        except ValueError as error:
            assert "needs an explicit sync= field" in str(error), str(error)
        else:
            raise AssertionError("a two-field in-image replacement was accepted")

    def claim_release_round_trip():
        image = _shared_tail_program()
        db = bed.db(entries=[(0x300, "second entry")])
        claims = bed.file("claims.txt", "")
        empty = bed.file("rep-empty.txt", "")
        worklist = _worklist_from_image(image, db, empty, claims, [])
        assert worklist.claim(0x300, "alice", "2026-01-02") == (
            "claimed 000300 alice 2026-01-02"
        )
        assert open(claims, encoding="utf-8").read() == "000300 alice 2026-01-02\n"
        assert worklist.summary()[-1] == "claimed: 1"
        assert "000300" not in [line.split()[0] for line in worklist.next_lines("size", 0)]
        reloaded = _worklist_from_image(image, db, empty, claims, [])
        assert reloaded.claim_at[0x300].who == "alice"
        assert reloaded.release(0x300) == "released 000300 alice"
        assert open(claims, encoding="utf-8").read() == ""
        assert reloaded.summary()[-1] == "claimed: 0"
        try:
            reloaded.release(0x300)
        except WorklistError as error:
            assert "is not claimed" in str(error), str(error)
        else:
            raise AssertionError("releasing an unclaimed function was not refused")

    def claim_refuses_unknown_replaced_and_claimed():
        image = _shared_tail_program()
        db = bed.db(entries=[(0x300, "second entry")])
        claims = bed.file("claims.txt", "")
        replacements = bed.file("rep-one.txt", "000200 fn_000200 sync=\n")
        worklist = _worklist_from_image(image, db, replacements, claims, [])
        for addr, pattern in (
            (0x700, "is not a function"),
            (0x200, "already replaced"),
        ):
            try:
                worklist.claim(addr, "bob", "2026-01-02")
            except WorklistError as error:
                assert pattern in str(error), str(error)
            else:
                raise AssertionError("claim %06X was not refused" % addr)
        worklist.claim(0x300, "bob", "2026-01-02")
        try:
            worklist.claim(0x300, "carol", "2026-01-03")
        except WorklistError as error:
            assert "already claimed" in str(error), str(error)
        else:
            raise AssertionError("second claim was not refused")
        assert open(claims, encoding="utf-8").read() == "000300 bob 2026-01-02\n"

    def order_easy_puts_executed_then_easy_leaves_first():
        image = _orders_program()
        db = bed.db(entries=[(0x300, "caller"), (0x500, "hardware"),
                             (0x600, "indirect")])
        claims = bed.file("claims.txt", "")
        empty = bed.file("rep-empty.txt", "")
        cold = _worklist_from_image(image, db, empty, claims, [])
        assert cold.next_lines("easy", 0) == [], cold.next_lines("easy", 0)

        run = bed.coverage("warm", [0x300, 0x500, 0x506])
        warm = _worklist_from_image(image, db, empty, claims, [run])
        assert [line.split()[0] for line in warm.next_lines("easy", 3)] == [
            "000300", "000500",
        ], warm.next_lines("easy", 3)

        run = bed.coverage("all", [0x100, 0x200, 0x300, 0x400, 0x500, 0x506])
        warm = _worklist_from_image(image, db, empty, claims, [run])
        assert [line.split()[0] for line in warm.next_lines("easy", 4)] == [
            "000200", "000400", "000300", "000500",
        ], warm.next_lines("easy", 4)

    def order_hot_follows_executed_instructions():
        image = _orders_program()
        db = bed.db(entries=[(0x300, "caller"), (0x500, "hardware"),
                             (0x600, "indirect")])
        claims = bed.file("claims.txt", "")
        empty = bed.file("rep-empty.txt", "")
        run = bed.coverage("warm", [0x300, 0x500, 0x506])
        worklist = _worklist_from_image(image, db, empty, claims, [run])
        order = [line.split()[0] for line in worklist.next_lines("hot", 0)]
        assert order == ["000500", "000300"], order

    def order_size_is_smallest_first():
        image = _orders_program()
        db = bed.db(entries=[(0x300, "caller"), (0x500, "hardware"),
                             (0x600, "indirect")])
        claims = bed.file("claims.txt", "")
        empty = bed.file("rep-empty.txt", "")
        run = bed.coverage("all", [0x100, 0x200, 0x300, 0x400, 0x500, 0x506])
        worklist = _worklist_from_image(image, db, empty, claims, [run])
        order = [line.split()[0] for line in worklist.next_lines("size", 0)]
        assert order == ["000200", "000400", "000300", "000500"], order
        assert len(worklist.next_lines("size", 2)) == 2

    def flags_and_counts_are_reported():
        image = _orders_program()
        db = bed.db(entries=[(0x300, "caller"), (0x500, "hardware"),
                             (0x600, "indirect")])
        claims = bed.file("claims.txt", "")
        empty = bed.file("rep-empty.txt", "")
        run = bed.coverage("warm", [0x300, 0x500, 0x506])
        worklist = _worklist_from_image(image, db, empty, claims, [run])
        rows = {}
        for addr in (0x100, 0x200, 0x300, 0x400, 0x500, 0x600):
            line = worklist._format(worklist.record(addr))
            row_addr, name, values = _fields(line)
            rows[row_addr] = (name, values)
        assert rows["000500"] == (
            "fn_000500",
            {"insns": 2, "bytes": 8, "callers": 0, "calls": 0, "indirect": 0,
             "hardware": 1, "executed": 1, "shared": 0},
        ), rows["000500"]
        assert rows["000600"][1]["indirect"] == 1, rows["000600"]
        assert rows["000600"][1]["calls"] == 0, rows["000600"]
        assert rows["000200"][1]["hardware"] == 0, rows["000200"]
        assert rows["000400"][1]["indirect"] == 0, rows["000400"]
        assert rows["000300"][1]["calls"] == 1, rows["000300"]
        assert rows["000300"][1]["executed"] == 1, rows["000300"]
        assert rows["000400"][1]["callers"] == 1, rows["000400"]
        assert rows["000400"][1]["executed"] == 0, rows["000400"]

    def translated_and_claimed_functions_are_not_offered():
        image = _orders_program()
        db = bed.db(entries=[(0x300, "caller"), (0x500, "hardware"),
                             (0x600, "indirect")])
        claims = bed.file("claims.txt", "")
        replacements = bed.file("rep-one.txt", "000200 fn_000200 sync=\n")
        run = bed.coverage("all", [0x100, 0x200, 0x300, 0x400, 0x500, 0x506])
        worklist = _worklist_from_image(image, db, replacements, claims, [run])
        worklist.claim(0x300, "alice", "2026-01-02")
        offered = [line.split()[0] for line in worklist.next_lines("size", 0)]
        assert "000200" not in offered, offered
        assert "000300" not in offered, offered
        assert offered == ["000400", "000500"], offered

    def eligibility_is_the_design_section_five_rule():
        image = _eligibility_program()
        db = bed.db(entries=[
            (0x200, "leaf"), (0x300, "loop"), (0x400, "sr writer"),
            (0x500, "trap"), (0x600, "shared a"), (0x606, "shared b"),
            (0xFF9000, "ram leaf"),
        ])
        claims = bed.file("claims.txt", "")
        empty = bed.file("rep-empty.txt", "")
        run = bed.coverage("all", [
            0x200, 0x300, 0x400, 0x500, 0x600, 0x606, 0x700, 0x702, 0xFF9000,
        ], size=0x1000000)
        worklist = _worklist_from_image(image, db, empty, claims, [run])
        expected = {
            0x200: (True, []),
            0x300: (False, ["does not return"]),
            0x400: (False, ["writes SR"]),
            0x500: (False, ["contains TRAP", "does not return"]),
            0x600: (False, ["shared by 1 other function(s)"]),
            0x606: (False, ["shared by 1 other function(s)"]),
            0xFF9000: (False, ["in a RAM segment"]),
        }
        for addr, (eligible, reasons) in expected.items():
            got_eligible, got_reasons = worklist.eligibility(addr)
            assert got_eligible == eligible, (addr, got_reasons)
            assert got_reasons == reasons, (addr, got_reasons)
        assert worklist.summary()[1] == "eligible: 1 of 8", worklist.summary()

    def show_prints_functions_metadata():
        image = _orders_program()
        db = bed.db(entries=[(0x300, "caller"), (0x500, "hardware"),
                             (0x600, "indirect")])
        claims = bed.file("claims.txt", "")
        empty = bed.file("rep-empty.txt", "")
        metadata = {
            "functions": [{
                "address": 0x200,
                "end": 0x202,
                "bytes": 2,
                "instructions": [{
                    "address": 0x200, "cost": 112, "extra": False,
                    "max_extra": 0, "hardware": "no", "writes_sr": False,
                }],
                "edges": [],
                "calls": [],
                "exits": [{"site": 0x200, "kind": "rts"}],
                "hardware": "no",
                "writes_sr": False,
                "shared": 0,
                "ram": False,
            }]
        }
        path = bed.file("functions.json", json.dumps(metadata))
        worklist = _worklist_from_image(
            image, db, empty, claims, [], functions_path=path
        )
        lines = worklist.show(0x200)
        text = "\n".join(lines)
        assert "metadata:" in text, text
        assert "  range: 000200-000202 bytes=2" in text, text
        assert "  000200 base=112 extra=no" in text, text
        assert "  exits:" in text and "    000200 rts" in text, text

    def show_reports_ranges_and_callees_without_a_listing():
        image = _orders_program()
        db = bed.db(entries=[(0x300, "caller"), (0x500, "hardware"),
                             (0x600, "indirect")])
        claims = bed.file("claims.txt", "")
        empty = bed.file("rep-empty.txt", "")
        worklist = _worklist_from_image(image, db, empty, claims, [])
        lines = worklist.show(0x300)
        assert lines[0].startswith("000300 fn_000300 insns=2 bytes=8"), lines[0]
        assert "ranges:" in lines, lines
        assert "  000300-000308" in lines, lines
        assert "  000400 fn_000400" in lines, lines
        assert lines[-1] == "status: translated", lines
        lowered = "\n".join(lines)
        assert "jsr" not in lowered and "rts" not in lowered, lowered
        try:
            worklist.show(0x700)
        except WorklistError as error:
            assert "is not a function" in str(error), str(error)
        else:
            raise AssertionError("show of a missing function was not refused")

    return [
        ("summary counts a shared tail once", summary_counts_a_shared_tail_once),
        ("replacement outside the image is listed",
         replacement_outside_the_image_is_listed),
        ("in-image replacement needs a sync field",
         in_image_replacement_needs_a_sync_field),
        ("claim release round trip", claim_release_round_trip),
        ("claim refuses unknown replaced and claimed",
         claim_refuses_unknown_replaced_and_claimed),
        ("order easy puts executed then easy leaves first",
         order_easy_puts_executed_then_easy_leaves_first),
        ("order hot follows executed instructions",
         order_hot_follows_executed_instructions),
        ("order size is smallest first", order_size_is_smallest_first),
        ("flags and counts are reported", flags_and_counts_are_reported),
        ("translated and claimed functions are not offered",
         translated_and_claimed_functions_are_not_offered),
        ("eligibility is the design section five rule",
         eligibility_is_the_design_section_five_rule),
        ("show reports ranges and callees without a listing",
         show_reports_ranges_and_callees_without_a_listing),
        ("show prints functions metadata", show_prints_functions_metadata),
    ]


def run_self_tests():
    bed = _Bed()
    tests = _self_tests(bed)
    failures = 0
    try:
        for name, test in tests:
            try:
                test()
                print("ok %s" % name)
            except AssertionError as error:
                failures += 1
                print("not ok %s: %s" % (name, error or "assertion failed"))
            except Exception as error:
                failures += 1
                print("not ok %s: %s: %s" % (name, type(error).__name__, error))
    finally:
        bed.close()
    if failures:
        print("FAIL: check-worklist %d of %d tests failed" % (failures, len(tests)))
        return 1
    print("PASS: check-worklist")
    return 0


def _address(text):
    try:
        return mask(int(text, 16))
    except ValueError:
        raise WorklistError("invalid address '%s'" % text)


GLOBAL_VALUE_OPTIONS = {
    "--rom", "--db", "--segment", "--replacements", "--claims", "--coverage",
    "--date", "--functions",
}


def _reorder(argv):
    """Accept the shared options on either side of the subcommand.

    The make targets put them after the subcommand, a person typing the
    command by hand usually puts them before it; argparse alone takes only one.
    """
    front = []
    rest = []
    index = 0
    while index < len(argv):
        token = argv[index]
        name = token.split("=", 1)[0]
        if name in GLOBAL_VALUE_OPTIONS:
            front.append(token)
            index += 1
            if "=" not in token and index < len(argv):
                front.append(argv[index])
                index += 1
            continue
        if name in ("--self-test", "--help", "-h"):
            front.append(token)
            index += 1
            continue
        rest.append(token)
        index += 1
    return front + rest


def main(argv):
    parser = argparse.ArgumentParser(
        prog="worklist.py", description="hand-decompilation progress and pick list"
    )
    parser.add_argument("--rom", default="rom/ristar.md")
    parser.add_argument("--db", default="db")
    parser.add_argument("--segment", action="append", default=[])
    parser.add_argument("--replacements")
    parser.add_argument("--claims", default="db/claims.txt")
    parser.add_argument("--coverage", action="append", default=[])
    parser.add_argument("--functions", default="build/gen/functions.json")
    parser.add_argument("--date", default=datetime.date.today().isoformat())
    parser.add_argument("--self-test", action="store_true")
    subparsers = parser.add_subparsers(dest="command")

    subparsers.add_parser("summary")

    next_parser = subparsers.add_parser("next")
    next_parser.add_argument(
        "--limit", type=int, default=20, help="0 lists every function"
    )
    next_parser.add_argument("--order", choices=ORDERS, default="easy")
    next_parser.add_argument("--max-insns", type=int, default=0)
    next_parser.add_argument("--no-stubs", action="store_true",
                             help="leave out one-instruction functions")

    claim_parser = subparsers.add_parser("claim")
    claim_parser.add_argument("address")
    claim_parser.add_argument("who")

    release_parser = subparsers.add_parser("release")
    release_parser.add_argument("address")

    show_parser = subparsers.add_parser("show")
    show_parser.add_argument("address")

    args = parser.parse_args(_reorder(argv))
    if args.self_test:
        return run_self_tests()
    if not args.command:
        parser.error("a command is required")

    try:
        worklist = load(args)
        if args.command == "summary":
            for line in worklist.summary():
                print(line)
        elif args.command == "next":
            for line in worklist.next_lines(args.order, args.limit,
                                            args.max_insns,
                                            not args.no_stubs):
                print(line)
        elif args.command == "show":
            for line in worklist.show(_address(args.address)):
                print(line)
        elif args.command == "claim":
            print(worklist.claim(_address(args.address), args.who, args.date))
        elif args.command == "release":
            print(worklist.release(_address(args.address)))
    except (WorklistError, ValueError, OSError) as error:
        print("FAIL: worklist %s" % error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
