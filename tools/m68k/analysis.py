"""Recursive-descent discovery of 68000 functions in a game image.

The result is deliberately a *report* as much as a code map: anything the
analysis cannot explain (code outside the image, undecodable bytes reached by
control flow, two instructions claiming the same byte, indirect transfers the
database does not resolve) is recorded instead of aborting, because the first
runs over a real game are expected to be incomplete.
"""

import json
import os

from .decode import decode, format_insn
from .image import ADDRESS_SPACE, mask
from .jumptables import Table, scan as scan_jump_tables
from . import indirect_db

SCANNER_KINDS = {"bra": "branch", "woff": "offset", "uwoff": "offset"}


class Function:
    def __init__(self, entry, name):
        self.entry = entry
        self.name = name
        self.insns = {}
        self.insn_lengths = {}
        self.tail_calls = []
        self.calls = []

    def add(self, insn):
        self.insns[insn.addr] = insn

    def finalize(self):
        self.insns = dict(sorted(self.insns.items()))
        self.insn_lengths = {addr: insn.length for addr, insn in self.insns.items()}
        self.tail_calls = sorted(set(self.tail_calls))
        self.calls = sorted(set(self.calls))

    def to_json(self):
        return {
            "entry": self.entry,
            "name": self.name,
            "insns": [[addr, length] for addr, length in self.insn_lengths.items()],
            "tail_calls": self.tail_calls,
            "calls": self.calls,
        }


class Analysis:
    def __init__(self, image):
        self.image = image
        self.functions = {}
        self.entries = []
        self.names = {}
        self.db_entries = {}
        self.indirect = {}
        self.code_map = bytearray(ADDRESS_SPACE)
        self.instruction_starts = set()
        self.duplicated = {}
        self.external_targets = {}
        self.illegal_reached = set()
        self.overlaps = {}
        self.unresolved_indirect_sites = {}
        self.static_targets = set()
        self.jump_tables = {}
        self.indirect_classes = {}
        self.site_db = indirect_db.SiteDb()
        self.speculative_entries = set()
        self._cache = {}
        self._entry_set = set()

    def read_db(self, db_dir):
        if db_dir is None:
            return
        self.db_entries = _read_entries(os.path.join(db_dir, "entries.txt"))
        self.indirect = _read_edges(os.path.join(db_dir, "indirect.txt"))
        self.names = _read_names(os.path.join(db_dir, "names.json"))
        self.site_db = indirect_db.read(db_dir)

    def name_for(self, entry):
        return self.names.get(entry, "fn_%06X" % entry)

    def is_entry(self, addr):
        return addr in self._entry_set

    def insn_at(self, addr):
        insn = self._cache.get(addr)
        if insn is None:
            insn = decode(self.image.flat, addr)
            self._cache[addr] = insn
        return insn

    def _mark(self, insn):
        addr = insn.addr
        length = insn.length
        if self.code_map[addr] == 1:
            self.instruction_starts.add(addr)
            return
        conflict = None
        for offset in range(length):
            position = addr + offset
            if position >= ADDRESS_SPACE:
                break
            existing = self.code_map[position]
            if existing and not (offset == 0 and existing == 1):
                conflict = self._owner_start(position)
                break
        if conflict is None:
            for offset in range(length):
                position = addr + offset
                if position >= ADDRESS_SPACE:
                    break
                if self.code_map[position] == 0:
                    self.code_map[position] = 1 if offset == 0 else 2
        elif addr not in self.overlaps:
            self.overlaps[addr] = (length, conflict)
        self.instruction_starts.add(addr)

    def _owner_start(self, position):
        while position > 0 and self.code_map[position] != 1:
            position -= 1
        return position

    def _initial_entries(self):
        entries = set()
        for offset in [4] + list(range(8, 0x100, 4)):
            value = self.image.read_long(offset)
            if value is None:
                continue
            addr = mask(value)
            if addr % 2 == 0 and self.image.contains(addr):
                entries.add(addr)
        entries.update(self.db_entries)
        entries.update(self.static_targets)
        for items in self.site_db.consts.values():
            for target, _, _ in items:
                if target % 2 == 0 and self.image.contains(target):
                    entries.add(target)
        for edges in self.indirect.values():
            for kind, target in edges:
                if kind in ("j", "c"):
                    addr = mask(target)
                    if addr % 2 == 0 and self.image.contains(addr):
                        entries.add(addr)
        return entries

    def discover(self):
        entries = self._initial_entries()
        stack = sorted(entries, reverse=True)
        visited = set()
        while stack:
            addr = stack.pop()
            if addr in visited:
                continue
            if not self.image.contains(addr):
                continue
            visited.add(addr)
            insn = self.insn_at(addr)
            self._mark(insn)
            flow = insn.flow
            if flow == "next":
                self._discover_next(stack, entries, addr, addr + insn.length)
            elif flow == "cond":
                self._discover_next(stack, entries, addr, addr + insn.length)
                self._discover_next(stack, entries, addr, mask(insn.target))
            elif flow == "jump":
                self._discover_next(stack, entries, addr, mask(insn.target))
            elif flow == "call":
                self._discover_call(stack, entries, mask(insn.target))
                self._discover_next(stack, entries, addr, addr + insn.length)
            elif flow == "callind":
                for kind, target in self.indirect.get(addr, ()):
                    if kind == "c":
                        self._discover_call(stack, entries, mask(target))
                self._discover_next(stack, entries, addr, addr + insn.length)
            elif flow == "jumpind":
                for kind, target in self.indirect.get(addr, ()):
                    if kind == "j":
                        self._discover_call(stack, entries, mask(target))
            elif flow == "illegal":
                self.illegal_reached.add(addr)
        self.entries = sorted(entries)
        self._entry_set = set(self.entries)

    def crosses_segment(self, source, target):
        """True when a static transfer leaves its segment for a different one.

        A segment is filled at run time from a compressed image, so code in it
        is not the ROM's code even when the bytes look the same.  The target
        therefore has to be its own function: the caller tails into it and the
        translator can put the segment-content guard at that function's entry.
        """
        target = mask(target)
        target_segment = self.image.segment_of(target)
        return target_segment is not None and target_segment is not self.image.segment_of(source)

    def _discover_next(self, stack, entries, source, addr):
        addr = mask(addr)
        if addr % 2 or not self.image.contains(addr):
            return
        if self.crosses_segment(source, addr) and addr not in entries:
            entries.add(addr)
        stack.append(addr)

    def _indirect_targets(self, addr, kind):
        targets = [
            mask(target)
            for edge, target in self.indirect.get(addr, ())
            if edge == kind
        ]
        targets.extend(target for target, _, _ in self.site_db.consts.get(addr, ()))
        table = self.jump_tables.get(addr)
        if table is not None:
            targets.extend(table.targets)
        return sorted(set(targets))

    def recover_tables(self):
        """Follow every indirect site whose table lies in the image.

        Returns the number of targets that were not already entries, so the
        caller can run the discovery and the table scan to a joint fixed point.
        """
        tables, classes = scan_jump_tables(self)
        for site in self.site_db.record_sites():
            targets = self.site_db.reasoned_targets(site, self.image)
            targets.extend(
                target for target, _, _, _ in self.site_db.specs.get(site, ())
                if target in self._entry_set
            )
            if self.site_db.is_open(site):
                targets.extend(mask(target) for _, target in self.indirect.get(site, ()))
            base, kind, stride, bound = self.site_db.describe(site)
            # Readers of analysis.json (names.py, callgraph.py) count a table's
            # entries as len(targets) and know the scanner's kind names.
            slotted = [
                target
                for record in self.site_db.tables.get(site, ())
                for target in record.targets(self.image)
            ]
            rest = sorted(set(targets) - set(slotted))
            kind = SCANNER_KINDS.get(kind, kind)
            tables[site] = Table(site, base, kind, "db", stride, slotted + rest, bound)
        self.jump_tables = tables
        self.indirect_classes = classes
        known = set(self.entries) | self.static_targets
        added = 0
        for table in tables.values():
            for target in table.targets:
                if target not in known:
                    known.add(target)
                    added += 1
                self.static_targets.add(target)
        return added

    def _discover_call(self, stack, entries, addr):
        if addr % 2 or not self.image.contains(addr):
            return
        if addr not in entries:
            entries.add(addr)
        stack.append(addr)

    def build_functions(self):
        self.unresolved_indirect_sites = {}
        for entry in self.entries:
            function = Function(entry, self.name_for(entry))
            self._walk_body(function)
            function.finalize()
            self.functions[entry] = function
        counts = {}
        for function in self.functions.values():
            for addr in function.insns:
                counts[addr] = counts.get(addr, 0) + 1
        self.duplicated = {addr: count for addr, count in counts.items() if count > 1}

    def _walk_body(self, function):
        entry = function.entry
        stack = [entry]
        seen = set()
        while stack:
            addr = stack.pop()
            if addr in seen:
                continue
            if addr != entry and addr in self._entry_set:
                function.tail_calls.append(addr)
                continue
            if not self.image.contains(addr):
                continue
            seen.add(addr)
            insn = self.insn_at(addr)
            self._mark(insn)
            function.add(insn)
            flow = insn.flow
            if flow == "next":
                self._follow(function, insn, stack, addr + insn.length)
            elif flow == "cond":
                self._follow(function, insn, stack, addr + insn.length)
                self._follow(function, insn, stack, mask(insn.target))
            elif flow == "jump":
                self._follow(function, insn, stack, mask(insn.target))
            elif flow == "call":
                self._call(function, insn, mask(insn.target))
                self._follow(function, insn, stack, addr + insn.length)
            elif flow == "callind":
                for target in self._indirect_targets(addr, "c"):
                    self._call(function, insn, mask(target))
                self._follow(function, insn, stack, addr + insn.length)
            elif flow == "jumpind":
                targets = self._indirect_targets(addr, "j")
                if not targets:
                    self.unresolved_indirect_sites[addr] = insn
                for target in targets:
                    if self.image.contains(target):
                        function.tail_calls.append(target)
                    else:
                        self._record_external(insn, target)
            elif flow == "illegal":
                self.illegal_reached.add(addr)

    def _follow(self, function, insn, stack, target):
        target = mask(target)
        if target % 2 or not self.image.contains(target):
            self._record_external(insn, target)
            return
        stack.append(target)

    def _call(self, function, insn, target):
        target = mask(target)
        if target % 2 or not self.image.contains(target):
            self._record_external(insn, target)
            return
        function.calls.append(target)

    def _record_external(self, insn, target):
        self.external_targets[(insn.addr, target)] = insn

    def add_speculative_entries(self):
        """Give every speculative target its own function, after the fixed point.

        A speculative entry is in the function table but is not a body
        boundary: no other function's body changes, and it cannot feed the
        table scan.  Direct calls out of a speculative body that are not yet
        entries become speculative entries too, so the body never reaches an
        address the function table lacks.
        """
        pending = sorted(
            target for target in self.site_db.spec_targets()
            if target not in self._entry_set and self.image.contains(target)
        )
        while pending:
            entry = pending.pop()
            if entry in self.functions:
                continue
            function = Function(entry, self.name_for(entry))
            self._walk_body(function)
            function.finalize()
            self.functions[entry] = function
            self.speculative_entries.add(entry)
            for target in function.calls:
                if target not in self.functions and self.image.contains(target):
                    pending.append(target)
        self.entries = sorted(set(self.entries) | self.speculative_entries)
        counts = {}
        for function in self.functions.values():
            for addr in function.insns:
                counts[addr] = counts.get(addr, 0) + 1
        self.duplicated = {addr: count for addr, count in counts.items() if count > 1}

    def duplicated_instruction_count(self):
        return len(self.duplicated)

    def to_json(self):
        return {
            "segments": [
                {"base": segment.base, "size": len(segment), "name": segment.name}
                for segment in self.image.segments
            ],
            "entries": self.entries,
            "functions": [function.to_json() for function in self.functions.values()],
            "problems": {
                "external_targets": [
                    [addr, target] for addr, target in sorted(self.external_targets)
                ],
                "illegal_reached": sorted(self.illegal_reached),
                "overlaps": [
                    [addr, length, conflict]
                    for addr, (length, conflict) in sorted(self.overlaps.items())
                ],
                "unresolved_indirect_sites": [
                    [addr, insn.op]
                    for addr, insn in sorted(self.unresolved_indirect_sites.items())
                ],
            },
            "jump_tables": [
                table.to_json() for _, table in sorted(self.jump_tables.items())
            ],
            "stats": {
                "functions": len(self.functions),
                "instructions": len(self.instruction_starts),
                "duplicated_instructions": self.duplicated_instruction_count(),
            },
        }

    def save(self, path):
        directory = os.path.dirname(path)
        if directory:
            os.makedirs(directory, exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as handle:
            json.dump(self.to_json(), handle, separators=(",", ":"))
            handle.write("\n")

    @classmethod
    def load(cls, path, image=None):
        with open(path, "r", encoding="utf-8") as handle:
            data = json.load(handle)
        result = cls(image)
        result.entries = list(data.get("entries", []))
        result._entry_set = set(result.entries)
        problems = data.get("problems", {})
        for addr, target in problems.get("external_targets", []):
            result.external_targets[(addr, target)] = None
        result.illegal_reached = set(problems.get("illegal_reached", []))
        result.overlaps = {
            addr: (length, conflict)
            for addr, length, conflict in problems.get("overlaps", [])
        }
        for addr, op in problems.get("unresolved_indirect_sites", []):
            result.unresolved_indirect_sites[addr] = _OpInsn(addr, op)
        for item in data.get("functions", []):
            function = Function(item["entry"], item["name"])
            function.tail_calls = list(item.get("tail_calls", []))
            function.calls = list(item.get("calls", []))
            for addr, length in item.get("insns", []):
                function.insn_lengths[addr] = length
                if image is not None:
                    insn = result.insn_at(addr)
                    function.insns[addr] = insn
                    result._mark(insn)
            result.functions[function.entry] = function
        counts = {}
        for function in result.functions.values():
            for addr in function.insn_lengths:
                counts[addr] = counts.get(addr, 0) + 1
        result.duplicated = {addr: count for addr, count in counts.items() if count > 1}
        return result

    def describe(self, addr):
        insn = self._cache.get(addr)
        if insn is None:
            insn = self.insn_at(addr)
        return format_insn(insn)


class _OpInsn:
    __slots__ = ("addr", "op")

    def __init__(self, addr, op):
        self.addr = addr
        self.op = op


def _read_lines(path):
    try:
        with open(path, "r", encoding="utf-8") as handle:
            return handle.read().splitlines()
    except FileNotFoundError:
        return []


def _read_entries(path):
    entries = {}
    for number, line in enumerate(_read_lines(path), 1):
        if not line.strip():
            continue
        fields = line.split(None, 1)
        try:
            addr = int(fields[0], 16)
        except ValueError:
            raise ValueError("%s:%d: invalid entry line" % (path, number))
        entries[mask(addr)] = fields[1] if len(fields) > 1 else ""
    return entries


def _read_edges(path):
    edges = {}
    for number, line in enumerate(_read_lines(path), 1):
        if not line.strip():
            continue
        fields = line.split()
        if len(fields) != 3:
            raise ValueError("%s:%d: invalid edge line" % (path, number))
        kind = fields[0].lower()
        try:
            source = int(fields[1], 16)
            target = int(fields[2], 16)
        except ValueError:
            raise ValueError("%s:%d: invalid edge line" % (path, number))
        edges.setdefault(mask(source), []).append((kind, mask(target)))
    return edges


def _read_names(path):
    try:
        with open(path, "r", encoding="utf-8") as handle:
            data = json.load(handle)
    except FileNotFoundError:
        return {}
    functions = data.get("functions", {})
    return {int(addr, 16): name for addr, name in functions.items()}


def analyze(image, db_dir=None):
    result = Analysis(image)
    result.read_db(db_dir)
    result.discover()
    while True:
        result.build_functions()
        if not result.recover_tables():
            break
        result.discover()
    result.add_speculative_entries()
    return result
