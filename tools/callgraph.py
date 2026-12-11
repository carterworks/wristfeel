#!/usr/bin/env python3
"""Build the whole-program call graph and the first program map data.

    python3 tools/callgraph.py --rom rom/ristar.md --db db \
        --segment FF9000:build/gen/ramcode_ff9000.bin:ff9000 \
        --coverage build/ref/idle --coverage build/ref/level1 \
        --subsystems db/subsystems.txt \
        --out build/analysis/callgraph.json --txt build/analysis/callgraph.txt

Edges come from the static analysis, never from a trace:

- call: a direct BSR/JSR to another function entry
- tail: a static branch, jump or fall-through into another function entry
- jump-table / call-table: a target of a recovered jump table (tools/m68k/jumptables.py)
- jump-indirect / call-indirect: a target from db/indirect.txt, observed in a
  reference run or inferred by hand

A table edge carries the table base and the slot index the target occupies, so a
reader does not have to rebuild the dispatcher's lea and index by hand.  A table
whose entries run into another recovered table is trimmed at the inner base for
the `tables:` section; `--table-target` reports placements in the over-wide range
under the inner table but keeps their original dispatcher.  The recovered
entries and the analysis database are not rewritten here.  Those tables are
printed as `suspect:` lines (the mode table 003B24 is the known case: 24 real
entries, 472 recovered because the object table 003B84 follows it).

Modes:

    tools/callgraph.py ...                    build and write json + txt
    tools/callgraph.py --check-tables ...     verify the written files from ROM
    tools/callgraph.py --table-target 000528  report the slots that reach a function

An indirect database edge whose target is an interrupt vector entry is dropped:
the reference hook records such an edge when an interrupt is taken at the
indirect transfer, so the handler was entered by the hardware, not by the jump
(docs/notes/analysis_first_report.md describes the same artifact for `r` edges).

Roots are the reset vector, the level-6 autovector (0x78, vertical interrupt)
and the level-4 vector (0x70, horizontal interrupt).  The level-4 vector points
at the six-byte RAM trampoline FFEA70, so the trampoline's installable handlers
(the db entries whose note says "hint handler via FFEA70 trampoline") are the
horizontal-interrupt roots.

The self-check refuses an edge whose endpoint is not a function and compares
the function count with build/gen/analysis_report.txt when that file exists.
The last line is `PASS: callgraph functions=<n> edges=<n>`.
"""

import argparse
import json
import os
import re
import sys

try:
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from m68k.analysis import analyze
    from m68k.decode import decode
    from m68k.image import Image, mask
except Exception as error:
    print("FAIL: callgraph (cannot import tools/m68k: %s)" % error)
    sys.exit(1)

CALL_KINDS = ("call", "tail")
INDIRECT_KINDS = ("call-table", "jump-table", "call-indirect", "jump-indirect")
ALL_KINDS = CALL_KINDS + INDIRECT_KINDS
TABLE_KINDS = ("call-table", "jump-table")
KIND_ORDER = {kind: index for index, kind in enumerate(ALL_KINDS)}
ENCODING_LONG = "long-absolute"
ENCODING_OFFSET = "word-offset"
ENCODING_OFFSET_SIGNED = "word-offset-signed"
ENCODING_BRANCH = "branch-slot"
ENCODING_UNKNOWN = "unknown"
BRANCH_ENTRY_FLOWS = frozenset({"jump", "cond", "ret", "rte"})
RESET_VECTOR = 4
VBLANK_VECTOR = 0x78
HBLANK_VECTOR = 0x70
HINT_NOTE = "hint handler via FFEA70 trampoline"


def read_lines(path):
    try:
        with open(path, "r", encoding="utf-8") as handle:
            return handle.read().splitlines()
    except FileNotFoundError:
        return []


def read_subsystems(path):
    tags = {}
    for number, line in enumerate(read_lines(path), 1):
        if not line.strip():
            continue
        fields = line.split()
        if len(fields) != 2:
            raise SystemExit("%s:%d: expected ADDRESS SUBSYSTEM" % (path, number))
        tags[int(fields[0], 16) & 0xFFFFFF] = fields[1]
    return tags


def read_hint_handlers(db_dir):
    handlers = set()
    path = os.path.join(db_dir, "entries.txt")
    for line in read_lines(path):
        fields = line.split(None, 1)
        if len(fields) != 2:
            continue
        if HINT_NOTE in fields[1]:
            handlers.add(int(fields[0], 16) & 0xFFFFFF)
    return handlers


def read_coverage(directory):
    path = os.path.join(directory, "coverage.bin")
    try:
        with open(path, "rb") as handle:
            return handle.read()
    except FileNotFoundError:
        return None


def read_report_functions(path):
    for line in read_lines(path):
        match = re.match(r"functions:\s*(\d+)", line)
        if match:
            return int(match.group(1))
    return None


def read_address_names(db_dir):
    """Names the naming database has for an address, functions first."""
    names = {}
    for section in ("ram.txt", "functions.txt"):
        path = os.path.join(db_dir, "names", section)
        for line in read_lines(path):
            fields = line.split(None, 2)
            if len(fields) < 2:
                continue
            try:
                names[int(fields[0], 16) & 0xFFFFFF] = fields[1]
            except ValueError:
                continue
    return names


def signed_word(value):
    return value - 0x10000 if value & 0x8000 else value


def table_split(base, entries, stride, bases):
    """Trim a recovered table at the first recovered table inside its range.

    Returns (effective entries, inner base or None).  A recovered table can run
    past the real end of its table and cover the next table; the analysis keeps
    both, so the report splits the outer one without changing the database.
    """
    inner = [other for other in bases if base < other < base + entries * stride]
    if not inner:
        return entries, None
    other = min(inner)
    delta = other - base
    if delta % stride:
        return entries, other
    return delta // stride, other


def table_encoding(reader, base, targets, stride, kind):
    """The encoding that reproduces every stored target, or unknown."""
    if kind == "long":
        return ENCODING_LONG
    if kind == "branch":
        return ENCODING_BRANCH
    unsigned_ok = True
    signed_ok = True
    for slot, target in enumerate(targets):
        word = reader.read_word(base + slot * stride)
        if word is None:
            return ENCODING_UNKNOWN
        if mask(base + word) != mask(target):
            unsigned_ok = False
        if mask(base + signed_word(word)) != mask(target):
            signed_ok = False
    if unsigned_ok:
        return ENCODING_OFFSET
    if signed_ok:
        return ENCODING_OFFSET_SIGNED
    return ENCODING_UNKNOWN


def table_entry_target(reader, record, slot):
    """Re-read one table slot with the record's encoding.

    Returns (target, problem).  `problem` is None when the slot decodes as a
    valid entry; the caller compares `target` with the edge's target.
    """
    base = record["base"]
    stride = record["stride"]
    encoding = record["encoding"]
    if slot < 0 or slot >= record["recovered"]:
        return None, "slot outside the recovered table"
    position = base + slot * stride
    if encoding == ENCODING_LONG:
        value = reader.read_long(position)
        if value is None:
            return None, "slot outside the image"
        return mask(value), None
    if encoding in (ENCODING_OFFSET, ENCODING_OFFSET_SIGNED):
        word = reader.read_word(position)
        if word is None:
            return None, "slot outside the image"
        if encoding == ENCODING_OFFSET_SIGNED:
            word = signed_word(word)
        return mask(base + word), None
    if encoding == ENCODING_BRANCH:
        if slot >= record["recovered"] - int(record.get("trailing") or 0):
            return mask(position), None
        insn = decode(reader.flat, position)
        if insn.length != stride:
            return mask(position), "branch entry is %d bytes, not %d" % (
                insn.length, stride)
        if insn.flow not in BRANCH_ENTRY_FLOWS:
            return mask(position), "entry is not a branch"
        return mask(position), None
    return None, "table has no usable encoding"


def verify_table_entry(reader, record, slot, target):
    if record is None:
        return ["no table record"]
    expected, problem = table_entry_target(reader, record, slot)
    if problem is not None:
        return [problem]
    if expected != mask(target):
        return ["slot holds %06X, edge says %06X" % (expected, mask(target))]
    return []


SIDECAR_KINDS = {"bra": "branch", "long": "long", "woff": "offset", "uwoff": "offset"}
CODE_SLOT_BOUNDS = ("ctl", "inline")
SLOT_EXTENDING_BOUNDS = ("sibling", "peer")


class SlotTable:
    """One table in the image whose slot I holds target I: a scanner table,
    or one `table`/`list` record of db/indirect_sites.txt.  A site's other
    reasoned targets (walk, range, const, spec) have no slot.  TRAILING is
    the number of last slots that are code rather than one branch each."""
    __slots__ = ("site", "base", "kind", "stride", "targets", "bound", "trailing")

    def __init__(self, site, base, kind, stride, targets, bound, trailing):
        self.site = site
        self.base = base
        self.kind = kind
        self.stride = stride
        self.targets = targets
        self.bound = bound
        self.trailing = trailing


def trailing_code_slots(analysis, record):
    """The last slots of a bra table that are not one branch of the stride:
    the code slots a `sibling@` or `peer@` bound added (the gate checked them
    as code on the original)."""
    count = 0
    for slot in range(record.count - 1, -1, -1):
        insn = analysis.insn_at(record.base + slot * record.stride)
        if insn.length == record.stride and insn.flow in BRANCH_ENTRY_FLOWS:
            break
        count += 1
    return count


def slot_tables(analysis, site):
    table = analysis.jump_tables.get(site)
    if table is None:
        return []
    site_db = getattr(analysis, "site_db", None)
    if site_db is None or site not in site_db.record_sites():
        return [SlotTable(site, table.base, table.kind, table.stride, list(table.targets),
                          table.bound, table.bound == "trailing code entry")]
    found = []
    for record in site_db.tables.get(site, ()):
        targets = record.targets(analysis.image)
        trailing = 0
        if record.kind == "bra" and record.bound in CODE_SLOT_BOUNDS:
            trailing = 1
        elif record.kind == "bra" and record.bound in SLOT_EXTENDING_BOUNDS:
            trailing = trailing_code_slots(analysis, record)
        found.append(SlotTable(
            site, record.base, SIDECAR_KINDS[record.kind], record.stride,
            targets, "%s@%06X" % (record.bound, record.cited[0]), trailing))
    for record in site_db.lists.get(site, ()):
        found.append(SlotTable(
            site, record.base, "long", record.stride, record.targets(analysis.image),
            "term@%06X" % record.cited[0], False))
    return found


def build_table_records(analysis, names):
    """One record per table base in the image, ordered by base."""
    grouped = {}
    for site in analysis.jump_tables:
        for table in slot_tables(analysis, site):
            grouped.setdefault(table.base, []).append(table)
    bases = sorted(grouped)
    records = []
    for base in bases:
        tables = grouped[base]
        canonical = max(tables, key=lambda table: len(table.targets))
        recovered = len(canonical.targets)
        stride = canonical.stride
        kind = canonical.kind
        entries, inner = table_split(base, recovered, stride, bases)
        suspect = None
        if inner is not None and entries != recovered:
            suspect = "entries run into table %06X at slot %d" % (inner, entries)
        elif inner is not None:
            suspect = "entries overlap table %06X" % inner
        if suspect is None and kind != "branch":
            for slot in range(recovered):
                position = base + slot * stride
                if position in analysis.instruction_starts:
                    suspect = "entries run into code at %06X" % position
                    break
        encoding = table_encoding(
            analysis.image, base, canonical.targets, stride, kind)
        if encoding == ENCODING_UNKNOWN:
            suspect = suspect or "entries do not decode as one encoding"
        sites = []
        for table in sorted(tables, key=lambda item: item.site):
            flow = analysis.insn_at(table.site).flow
            sites.append({
                "site": table.site,
                "kind": "call-table" if flow == "callind" else "jump-table",
                "entries": len(table.targets),
                "bound": table.bound,
            })
        records.append({
            "base": base,
            "entries": entries,
            "recovered": recovered,
            "stride": stride,
            "kind": kind,
            "encoding": encoding,
            # A branch table's base is slot 0, so a name there is the slot
            # function's; the names database has no table category.
            "name": None if kind == "branch" else names.get(base),
            "suspect": suspect,
            "trailing": max((table.trailing for table in tables if len(table.targets) == recovered),
                            default=0),
            "sites": sites,
        })
    return records


def interrupt_handlers(image):
    handlers = set()
    for offset in range(0x60, 0x80, 4):
        value = image.read_long(offset)
        if value is not None:
            handlers.add(mask(value))
    return handlers


class Graph:
    def __init__(self, analysis, image, subsystems):
        self.analysis = analysis
        self.image = image
        self.subsystems = subsystems
        self.functions = analysis.functions
        self.edges = {}
        self.table_placements = {}
        self.bad_targets = []
        self.bad_sources = []
        self.unresolved = set(analysis.unresolved_indirect_sites)
        self.handlers = interrupt_handlers(image)
        self.skipped_artifacts = []
        self._add_edges()
        self.callees = {entry: {} for entry in self.functions}
        self.callers = {entry: {} for entry in self.functions}
        for (source, target, kind), sites in self.edges.items():
            self.callees[source].setdefault(target, []).append(kind)
            self.callers[target].setdefault(source, []).append(kind)

    def _edge(self, source, target, kind, site, table=None, slot=None):
        target = mask(target)
        if source not in self.functions:
            self.bad_sources.append((source, target, kind, site))
            return
        if target not in self.functions:
            self.bad_targets.append((source, target, kind, site))
            return
        key = (source, target, kind)
        self.edges.setdefault(key, set()).add(site)
        if table is not None:
            placement = (table, slot, site)
            placements = self.table_placements.setdefault(key, [])
            if placement not in placements:
                placements.append(placement)

    def _database_edge(self, source, target, kind, site):
        if mask(target) in self.handlers:
            item = (source, mask(target), kind, site)
            if item not in self.skipped_artifacts:
                self.skipped_artifacts.append(item)
            return
        self._edge(source, target, kind, site)

    def _add_edges(self):
        for entry, function in self.functions.items():
            insns = function.insns
            static_tails = set()
            indirect_targets = set()
            for addr in sorted(insns):
                insn = insns[addr]
                flow = insn.flow
                if flow == "call":
                    self._edge(entry, insn.target, "call", addr)
                elif flow == "callind":
                    for kind, target in self.analysis.indirect.get(addr, ()):
                        if kind == "c":
                            self._database_edge(entry, target, "call-indirect", addr)
                            indirect_targets.add(mask(target))
                    self._add_table(entry, addr, "call-table", indirect_targets)
                elif flow == "jumpind":
                    for kind, target in self.analysis.indirect.get(addr, ()):
                        if kind == "j":
                            self._database_edge(entry, target, "jump-indirect", addr)
                            indirect_targets.add(mask(target))
                    self._add_table(entry, addr, "jump-table", indirect_targets)
                elif flow in ("jump", "cond"):
                    target = mask(insn.target)
                    if target in self.functions:
                        static_tails.add(target)
                        self._edge(entry, target, "tail", addr)
            for target in function.tail_calls:
                the_target = mask(target)
                if the_target in static_tails or the_target in indirect_targets:
                    continue
                if insns:
                    site = max(insns)
                    site += insns[site].length
                else:
                    site = entry
                self._edge(entry, the_target, "tail", site)

    def _add_table(self, entry, addr, kind, indirect_targets):
        table = self.analysis.jump_tables.get(addr)
        if table is None:
            return
        slotted = set()
        for slots in slot_tables(self.analysis, addr):
            for slot, target in enumerate(slots.targets):
                self._edge(entry, target, kind, addr, slots.base, slot)
                indirect_targets.add(mask(target))
                slotted.add(mask(target))
        plain = "call-indirect" if kind == "call-table" else "jump-indirect"
        for target in table.targets:
            if mask(target) not in slotted:
                self._database_edge(entry, target, plain, addr)
                indirect_targets.add(mask(target))

    def table_edges_for(self, source, target, kinds):
        placements = []
        for kind in sorted(set(kinds), key=KIND_ORDER.get):
            for table, slot, site in self.table_placements.get(
                    (source, target, kind), ()):
                placements.append({
                    "kind": kind,
                    "table": table,
                    "slot": slot,
                    "site": site,
                })
        placements.sort(key=lambda item: (
            KIND_ORDER[item["kind"]], item["table"], item["slot"],
            item["site"]))
        return placements

    def edge_records(self):
        records = []
        for (source, target, kind), sites in self.edges.items():
            records.append({
                "from": source,
                "to": target,
                "kind": kind,
                "sites": sorted(sites),
                "table_edges": self.table_edges_for(source, target, (kind,)),
            })
        records.sort(key=lambda item: (
            item["from"], item["to"], KIND_ORDER[item["kind"]]))
        return records

    def adjacency(self):
        adjacency = {entry: set() for entry in self.functions}
        for source, target, _kind in self.edges:
            adjacency[source].add(target)
        return adjacency


def roots_of(graph, image, db_dir):
    roots = {}
    reset = image.read_long(RESET_VECTOR)
    if reset is not None and mask(reset) in graph.functions:
        roots["reset"] = mask(reset)
    vblank = image.read_long(VBLANK_VECTOR)
    if vblank is not None and mask(vblank) in graph.functions:
        roots["vblank"] = mask(vblank)
    hblank = image.read_long(HBLANK_VECTOR)
    handlers = sorted(
        addr for addr in read_hint_handlers(db_dir) if addr in graph.functions)
    if hblank is not None and mask(hblank) in graph.functions:
        handlers.insert(0, mask(hblank))
    if handlers:
        roots["hblank"] = handlers
    return roots


def reachable(graph, roots, kinds):
    adjacency = graph.adjacency()
    allowed = set(kinds)
    out = {}
    for name, starts in roots.items():
        if isinstance(starts, int):
            starts = [starts]
        seen = set()
        stack = list(starts)
        while stack:
            node = stack.pop()
            if node in seen:
                continue
            seen.add(node)
            for target in adjacency[node]:
                if target in seen:
                    continue
                if any(kind in allowed for kind in
                       graph.callees[node].get(target, ())):
                    stack.append(target)
        out[name] = seen
    return out


def depths(adjacency, start):
    depth = {start: 0}
    queue = [start]
    head = 0
    while head < len(queue):
        node = queue[head]
        head += 1
        for target in adjacency[node]:
            if target not in depth:
                depth[target] = depth[node] + 1
                queue.append(target)
    return depth


def strongly_connected(adjacency):
    order = []
    seen = set()
    for start in sorted(adjacency):
        if start in seen:
            continue
        stack = [(start, iter(sorted(adjacency[start])))]
        seen.add(start)
        while stack:
            node, children = stack[-1]
            advanced = False
            for child in children:
                if child not in seen:
                    seen.add(child)
                    stack.append((child, iter(sorted(adjacency[child]))))
                    advanced = True
                    break
            if not advanced:
                stack.pop()
                order.append(node)
    reverse = {node: [] for node in adjacency}
    for node, targets in adjacency.items():
        for target in targets:
            reverse[target].append(node)
    component = {}
    components = []
    for start in reversed(order):
        if start in component:
            continue
        index = len(components)
        members = []
        stack = [start]
        component[start] = index
        while stack:
            node = stack.pop()
            members.append(node)
            for source in reverse[node]:
                if source not in component:
                    component[source] = index
                    stack.append(source)
        components.append(sorted(members))
    return component, components


def load_document(path):
    try:
        with open(path, "r", encoding="utf-8") as handle:
            return json.load(handle)
    except FileNotFoundError:
        print("FAIL: callgraph (no %s; run ./dev callgraph)" % path)
        return None
    except ValueError as error:
        print("FAIL: callgraph (%s is not valid json: %s)" % (path, error))
        return None


def covering_table(records, position):
    candidates = [
        record for record in records
        if record["base"] <= position < record["base"]
        + record["entries"] * record["stride"]
    ]
    if not candidates:
        return None
    return max(candidates, key=lambda record: record["base"])


def display_name(names, address, fallback):
    return names.get(address) or fallback or "fn_%06X" % address


def append_edge_lines(lines, arrow, other, item):
    """One line for the plain kinds, then one per table slot.

    The table fields are appended after the kind so an older reader that splits
    the line on whitespace and reads the first three fields keeps working.
    """
    placements = item.get("table_edges", [])
    plain = [kind for kind in item["kinds"] if kind not in TABLE_KINDS]
    if plain or not placements:
        lines.append("  %s %06X %s" % (
            arrow, other, ",".join(plain if plain else item["kinds"])))
    for placement in placements:
        lines.append("  %s %06X %s table=%06X slot=%d site=%06X" % (
            arrow, other, placement["kind"], placement["table"],
            placement["slot"], placement["site"]))


def table_target_report(document, address, names):
    """Lines for one function and the table slots that reach it."""
    records = {record["base"]: record for record in document.get("tables", [])}
    functions = {function["address"]: function for function in document["functions"]}
    function = functions.get(address)
    lines = ["table-target %06X" % address]
    if function is None:
        lines.append("  no function entry at %06X" % address)
        return lines, None
    lines.append("  function %06X name=%s" % (
        address, display_name(names, address, function.get("name"))))

    raw = []
    owners = {}
    for source in document["functions"]:
        for item in source["callees"]:
            for placement in item.get("table_edges", []):
                owners.setdefault(placement["site"], set()).add(
                    source["address"])
            if item["to"] != address:
                continue
            for placement in item.get("table_edges", []):
                raw.append((source["address"], placement))

    facts = {}
    reattributed = {}
    for _source, placement in raw:
        record = records.get(placement["table"])
        if record is None:
            continue
        base = record["base"]
        slot = placement["slot"]
        position = base + slot * record["stride"]
        covering = covering_table(records.values(), position)
        if covering is not None and covering["base"] != base:
            inner_slot = (position - covering["base"]) // covering["stride"]
            if (covering["base"] + inner_slot * covering["stride"] == position):
                reattributed[base] = reattributed.get(base, 0) + 1
                base, slot = covering["base"], inner_slot
        fact = facts.setdefault(base, {"slots": {}, "sites": set()})
        fact["slots"].setdefault(slot, set()).add(placement["site"])
        fact["sites"].add(placement["site"])

    if not facts:
        callers = function.get("callers", [])
        direct_only = all(
            kind in CALL_KINDS for caller in callers for kind in caller["kinds"])
        if direct_only:
            lines.append(
                "  no table slot holds %06X; reached by direct calls only"
                % address)
        else:
            lines.append("  no table slot holds %06X" % address)
        if callers:
            lines.append("  callers (%d):" % len(callers))
            for caller in callers:
                lines.append("    %06X %s %s" % (
                    caller["from"], ",".join(caller["kinds"]),
                    display_name(names, caller["from"], None)))
        else:
            lines.append("  no callers")
        return lines, {"tables": 0, "slots": 0, "facts": facts}

    total_slots = 0
    for base in sorted(facts):
        fact = facts[base]
        record = records[base]
        slots = sorted(fact["slots"])
        total_slots += len(slots)
        lines.append(
            "  table %06X entries=%d recovered=%d stride=%d encoding=%s "
            "name=%s"
            % (base, record["entries"], record["recovered"], record["stride"],
               record["encoding"], record.get("name") or "-"))
        groups = {}
        for slot in slots:
            signature = tuple(sorted(fact["slots"][slot]))
            groups.setdefault(signature, []).append(slot)
        for signature in sorted(groups):
            sites = []
            for site in signature:
                for owner in sorted(owners.get(site, {site})):
                    sites.append("%06X in %06X (%s)" % (
                        site, owner,
                        display_name(names, owner, None)))
            lines.append("    slots=%s sites=%s" % (
                ",".join(str(slot) for slot in groups[signature]),
                ",".join(sites)))
        lines.append("    slots_with_target=%d others=%d" % (
            len(slots), len(slots) - 1))
    for base in sorted(reattributed):
        record = records[base]
        inner = covering_table(
            records.values(), base + record["entries"] * record["stride"])
        lines.append(
            "  note: table %06X recovered %d entries; %d placements from its "
            "over-wide range are reported under table %06X"
            % (base, record["recovered"], reattributed[base],
               inner["base"] if inner else 0))
    return lines, {"tables": len(facts), "slots": total_slots, "facts": facts}


EDGE_LINE = re.compile(
    r"^  (->|<-) ([0-9A-F]{6}) (\S+)"
    r"(?: table=([0-9A-F]{6}) slot=(\d+) site=([0-9A-F]{6}))?$")
FUNCTION_LINE = re.compile(r"^([0-9A-F]{6}) ")
TABLE_HEADER = re.compile(r"^tables: (\d+) \(table edges (\d+)\)$")
TABLE_LINE = re.compile(
    r"^  base=([0-9A-F]{6}) entries=(\d+) recovered=(\d+) stride=(\d+) "
    r"encoding=(\S+) kind=(\S+) sites=([0-9A-F,]+) name=(\S+)$")
SUSPECT_LINE = re.compile(r"^suspect: table ([0-9A-F]{6}) ")


def parse_txt_placements(path):
    placements = set()
    count = 0
    problems = []
    current = None
    for number, line in enumerate(read_lines(path), 1):
        header = FUNCTION_LINE.match(line)
        if header:
            current = int(header.group(1), 16)
            continue
        match = EDGE_LINE.match(line)
        if not match:
            continue
        direction, other, kind = match.group(1), int(match.group(2), 16), match.group(3)
        if match.group(4) is None:
            continue
        count += 1
        table = int(match.group(4), 16)
        slot = int(match.group(5))
        site = int(match.group(6), 16)
        if current is None:
            problems.append("%s:%d table edge before a function header"
                            % (path, number))
            continue
        if direction == "->":
            placements.add((current, other, kind, table, slot, site))
        else:
            placements.add((other, current, kind, table, slot, site))
    return placements, count, problems


def parse_txt_tables(path):
    records = {}
    suspect_bases = set()
    header = None
    for line in read_lines(path):
        match = TABLE_HEADER.match(line)
        if match:
            header = (int(match.group(1)), int(match.group(2)))
            continue
        match = TABLE_LINE.match(line)
        if match:
            records[int(match.group(1), 16)] = (
                int(match.group(2)), int(match.group(3)),
                int(match.group(4)), match.group(5), match.group(6),
                match.group(7).split(","), match.group(8))
            continue
        match = SUSPECT_LINE.match(line)
        if match:
            suspect_bases.add(int(match.group(1), 16))
    return records, suspect_bases, header


def check_tables(args):
    document = load_document(args.out)
    if document is None:
        return 1
    try:
        image = Image.from_rom(args.rom)
    except Exception as error:
        print("FAIL: callgraph (cannot read the ROM: %s)" % error)
        return 1
    for spec in args.segment:
        fields = spec.split(":")
        if len(fields) not in (2, 3):
            print("FAIL: callgraph (--segment needs BASE:FILE[:NAME], got %r)"
                  % spec)
            return 1
        base = int(fields[0], 16)
        with open(fields[1], "rb") as handle:
            data = handle.read()
        name = fields[2] if len(fields) == 3 else os.path.basename(fields[1])
        image.add_segment(base, data, name)
    names = read_address_names(args.db)
    failures = []
    tables = {record["base"]: record for record in document.get("tables", [])}
    summary = document.get("summary", {})

    placements = 0
    for edge in document["edges"]:
        if edge["kind"] in TABLE_KINDS and not edge.get("table_edges"):
            failures.append("%06X -> %06X %s has no table slot" % (
                edge["from"], edge["to"], edge["kind"]))
        for placement in edge.get("table_edges", []):
            placements += 1
            problems = verify_table_entry(
                image, tables.get(placement["table"]), placement["slot"],
                edge["to"])
            for problem in problems:
                failures.append("%06X -> %06X %s table=%06X slot=%d: %s" % (
                    edge["from"], edge["to"], edge["kind"],
                    placement["table"], placement["slot"], problem))
            if placement["site"] not in edge["sites"]:
                failures.append("%06X -> %06X: site %06X is not an edge site"
                                % (edge["from"], edge["to"], placement["site"]))

    if summary.get("edges") != len(document["edges"]):
        failures.append("summary edges %r != %d edge records" % (
            summary.get("edges"), len(document["edges"])))
    if summary.get("tables") != len(document["tables"]):
        failures.append("summary tables %r != %d table records" % (
            summary.get("tables"), len(document["tables"])))
    if summary.get("table_edges") != placements:
        failures.append("summary table_edges %r != %d placements" % (
            summary.get("table_edges"), placements))
    suspects = sum(1 for record in document["tables"] if record["suspect"])
    if summary.get("suspect_tables") != suspects:
        failures.append("summary suspect_tables %r != %d" % (
            summary.get("suspect_tables"), suspects))
    for base, record in tables.items():
        if not 0 < record["entries"] <= record["recovered"]:
            failures.append(
                "table %06X entries=%d recovered=%d are inconsistent"
                % (base, record["entries"], record["recovered"]))
        if record["encoding"] not in (
                ENCODING_LONG, ENCODING_OFFSET, ENCODING_OFFSET_SIGNED,
                ENCODING_BRANCH):
            failures.append("table %06X encoding %r is not a known encoding"
                            % (base, record["encoding"]))
    callee_placements = sum(
        len(item.get("table_edges", []))
        for function in document["functions"] for item in function["callees"])
    if callee_placements != placements:
        failures.append("%d callee placements != %d edge placements"
                        % (callee_placements, placements))
    from_functions = set()
    for function in document["functions"]:
        for item in function["callees"]:
            for placement in item.get("table_edges", []):
                from_functions.add((
                    function["address"], item["to"], placement["kind"],
                    placement["table"], placement["slot"], placement["site"]))
        for item in function["callers"]:
            for placement in item.get("table_edges", []):
                from_functions.add((
                    item["from"], function["address"], placement["kind"],
                    placement["table"], placement["slot"], placement["site"]))

    txt_placements, txt_count, txt_problems = parse_txt_placements(args.txt)
    failures.extend(txt_problems)
    if txt_count != 2 * placements:
        failures.append(
            "txt has %d table lines, expected %d (each placement is listed "
            "once as a callee and once as a caller)" % (txt_count, 2 * placements))
    from_json = set()
    for edge in document["edges"]:
        for placement in edge.get("table_edges", []):
            from_json.add((edge["from"], edge["to"], edge["kind"],
                           placement["table"], placement["slot"],
                           placement["site"]))
    if txt_placements != from_json:
        missing = len(from_json - txt_placements)
        extra = len(txt_placements - from_json)
        failures.append(
            "txt has %d table lines that disagree with json (missing %d, extra %d)"
            % (len(txt_placements), missing, extra))
    if from_functions != from_json:
        failures.append(
            "function rows and edge records disagree on %d placements"
            % len(from_functions ^ from_json))
    for source, target, kind, table, slot, site in txt_placements:
        problems = verify_table_entry(image, tables.get(table), slot, target)
        for problem in problems:
            failures.append("txt %06X -> %06X %s table=%06X slot=%d: %s" % (
                source, target, kind, table, slot, problem))

    txt_tables, txt_suspects, txt_header = parse_txt_tables(args.txt)
    if txt_header != (len(tables), placements):
        failures.append("txt tables header %r != (%d, %d)" % (
            txt_header, len(tables), placements))
    for base in sorted(set(tables) | set(txt_tables)):
        record = tables.get(base)
        if record is None:
            failures.append("txt lists table %06X that json does not" % base)
            continue
        expected = (
            record["entries"], record["recovered"], record["stride"],
            record["encoding"], record["kind"],
            ["%06X" % site["site"] for site in record["sites"]],
            record["name"] or "-")
        if txt_tables.get(base) != expected:
            failures.append("txt table %06X %r != %r" % (
                base, txt_tables.get(base), expected))
    expected_suspects = {base for base, record in tables.items()
                         if record["suspect"]}
    if txt_suspects != expected_suspects:
        failures.append("txt suspect tables %s != %s" % (
            sorted("%06X" % base for base in txt_suspects),
            sorted("%06X" % base for base in expected_suspects)))

    expected_mode_slots = [0, 1] + list(range(4, 14)) + [15, 16, 17, 22, 23]
    lines, facts = table_target_report(document, 0x000528, names)
    if facts is None:
        failures.append("table-target 000528 finds no function entry")
    else:
        mode_slots = sorted(facts["facts"].get(0x003B24, {"slots": {}})["slots"])
        if mode_slots != expected_mode_slots:
            failures.append(
                "table-target 000528 mode slots %s != %s"
                % (mode_slots, expected_mode_slots))
        object_slots = facts["facts"].get(0x003B84, {"slots": {}})["slots"]
        if len(object_slots) != 65:
            failures.append(
                "table-target 000528 has %d slots in 003B84, not 65"
                % len(object_slots))
    table_target_lines = lines

    if failures:
        for failure in failures[:40]:
            print("FAIL: check-callgraph-tables %s" % failure)
        if len(failures) > 40:
            print("FAIL: check-callgraph-tables ... %d more"
                  % (len(failures) - 40))
        return 1
    for line in table_target_lines:
        print(line)
    for base in sorted(tables):
        record = tables[base]
        if record.get("suspect"):
            print("suspect: table %06X %s" % (base, record["suspect"]))
    print("txt table placements verified: %d (%d lines)"
          % (len(txt_placements), txt_count))
    print("PASS: check-callgraph-tables tables=%d table_edges=%d"
          % (len(tables), placements))
    return 0


def run_table_target(args):
    target = args.table_target.strip()
    if target.upper().startswith("FN="):
        target = target[3:]
    try:
        address = int(target, 16) & 0xFFFFFF
    except ValueError:
        print("FAIL: table-target (bad function address %r)" % args.table_target)
        return 2
    document = load_document(args.out)
    if document is None:
        return 1
    lines, facts = table_target_report(
        document, address, read_address_names(args.db))
    for line in lines:
        print(line)
    if facts is None:
        print("FAIL: table-target no function entry at %06X" % address)
        return 1
    print("PASS: table-target address=%06X tables=%d slots=%d"
          % (address, facts["tables"], facts["slots"]))
    return 0


def main(argv):
    parser = argparse.ArgumentParser(
        prog="callgraph.py", description="whole-program call graph of the game")
    parser.add_argument("--rom", default="rom/ristar.md")
    parser.add_argument("--db", default="db")
    parser.add_argument("--segment", action="append", default=[])
    parser.add_argument("--coverage", action="append", default=[])
    parser.add_argument("--subsystems", default="db/subsystems.txt")
    parser.add_argument("--out", default="build/analysis/callgraph.json")
    parser.add_argument("--txt", default="build/analysis/callgraph.txt")
    parser.add_argument("--report", default="build/gen/analysis_report.txt")
    parser.add_argument("--quiet", action="store_true")
    parser.add_argument("--table-target", metavar="ADDR",
                        help="print the table slots that reach one function")
    parser.add_argument("--check-tables", action="store_true",
                        help="verify the written table data against the ROM")
    args = parser.parse_args(argv)

    if args.table_target is not None:
        return run_table_target(args)
    if args.check_tables:
        return check_tables(args)

    image = Image.from_rom(args.rom)
    for spec in args.segment:
        fields = spec.split(":")
        if len(fields) not in (2, 3):
            parser.error("--segment needs BASE:FILE[:NAME], got %r" % spec)
        base = int(fields[0], 16)
        with open(fields[1], "rb") as handle:
            data = handle.read()
        name = fields[2] if len(fields) == 3 else os.path.basename(fields[1])
        image.add_segment(base, data, name)

    analysis = analyze(image, args.db)
    subsystems = read_subsystems(args.subsystems)
    graph = Graph(analysis, image, subsystems)
    roots = roots_of(graph, image, args.db)

    if not args.coverage:
        for name in ("idle", "level1"):
            directory = os.path.join("build", "ref", name)
            if os.path.exists(os.path.join(directory, "coverage.bin")):
                args.coverage.append(directory)
    coverage = {}
    for directory in args.coverage:
        data = read_coverage(directory)
        if data is not None:
            coverage[os.path.basename(os.path.normpath(directory))] = data

    adjacency = graph.adjacency()
    all_reach = reachable(graph, roots, ALL_KINDS)
    direct_reach = reachable(graph, roots, CALL_KINDS)
    all_union = set()
    direct_union = set()
    for name in roots:
        all_union |= all_reach.get(name, set())
        direct_union |= direct_reach.get(name, set())
    depth = depths(adjacency, roots["reset"]) if "reset" in roots else {}

    component, components = strongly_connected(adjacency)
    recursive = [members for members in components
                 if len(members) > 1 or members[0] in adjacency[members[0]]]
    self_loops = {members[0] for members in recursive if len(members) == 1}

    vectors = {}
    for offset in range(8, 0x100, 4):
        value = image.read_long(offset)
        if value is None:
            continue
        target = mask(value)
        if target in graph.functions:
            vectors.setdefault(target, []).append(offset)

    table_records = build_table_records(analysis, read_address_names(args.db))
    table_edges = sum(len(placements)
                      for placements in graph.table_placements.values())

    records = []
    for entry in sorted(graph.functions):
        function = graph.functions[entry]
        callees = graph.callees[entry]
        callers = graph.callers[entry]
        reach_names = sorted(name for name in roots
                             if entry in all_reach.get(name, set()))
        direct_names = sorted(name for name in roots
                              if entry in direct_reach.get(name, set()))
        if reach_names:
            reach = "+".join(reach_names)
        else:
            reach = "unreachable"
        execution = {}
        for name, data in coverage.items():
            if image.segment_of(entry) is not None and entry >= 0xFF0000:
                execution[name] = None
                continue
            covered = 0
            for addr in function.insn_lengths:
                if addr < len(data) and data[addr]:
                    covered += 1
            execution[name] = {
                "executed": covered > 0,
                "instruction_starts": covered,
                "instructions": len(function.insn_lengths),
            }
        records.append({
            "address": entry,
            "name": analysis.name_for(entry),
            "subsystem": subsystems.get(entry),
            "bytes": sum(function.insn_lengths.values()),
            "instructions": len(function.insn_lengths),
            "depth_from_reset": depth.get(entry),
            "reach": reach,
            "reachable_from": reach_names,
            "direct_from": direct_names,
            "indirect_only": entry in all_union and entry not in direct_union,
            "vectors": vectors.get(entry, []),
            "scc": component[entry],
            "scc_size": len(components[component[entry]]),
            "self_recursive": entry in self_loops,
            "leaf": not callees,
            "caller_count": len(callers),
            "callee_count": len(callees),
            "execution": execution,
            "callees": [
                {"to": target, "kinds": sorted(set(kinds),
                                               key=KIND_ORDER.get),
                 "sites": sorted(set().union(*[
                     graph.edges[(entry, target, kind)] for kind in set(kinds)])),
                 "table_edges": graph.table_edges_for(entry, target, kinds)}
                for target, kinds in sorted(callees.items())
            ],
            "callers": [
                {"from": source, "kinds": sorted(set(kinds),
                                                 key=KIND_ORDER.get),
                 "sites": sorted(set().union(*[
                     graph.edges[(source, entry, kind)] for kind in set(kinds)])),
                 "table_edges": graph.table_edges_for(source, entry, kinds)}
                for source, kinds in sorted(callers.items())
            ],
        })

    kind_counts = {}
    for (_source, _target, kind) in graph.edges:
        kind_counts[kind] = kind_counts.get(kind, 0) + 1
    reach_counts = {}
    for record in records:
        reach_counts[record["reach"]] = reach_counts.get(record["reach"], 0) + 1
    indirect_only = sum(1 for record in records if record["indirect_only"])
    leaves = sum(1 for record in records if record["leaf"])
    top = sorted(
        records,
        key=lambda item: (-item["caller_count"], -len(item["callers"]),
                          item["address"]))[:50]
    top_called = [{
        "address": item["address"],
        "name": item["name"],
        "subsystem": item["subsystem"],
        "callers": item["caller_count"],
        "incoming_edges": len(item["callers"]),
        "execution": item["execution"],
    } for item in top]

    report_count = read_report_functions(args.report)
    failures = []
    report_note = None
    if report_count is not None and report_count != len(graph.functions):
        report_note = (
            "analysis_report has %d functions, graph has %d (stale report)"
            % (report_count, len(graph.functions)))
    if graph.bad_targets:
        first = graph.bad_targets[0]
        failures.append(
            "%d edges end outside the function list, first %06X -> %06X %s"
            % (len(graph.bad_targets), first[0], first[1], first[2]))
    if graph.bad_sources:
        failures.append("%d edges start outside the function list"
                        % len(graph.bad_sources))
    if "reset" not in roots:
        failures.append("the reset vector is not a function entry")
    missing_subsystems = sorted(set(subsystems) - set(graph.functions))
    if missing_subsystems:
        failures.append(
            "%d subsystem rows are not function entries, first %06X"
            % (len(missing_subsystems), missing_subsystems[0]))

    edge_count = len(graph.edges)
    root_counts = {}
    for name in roots:
        root_counts[name] = len(all_reach.get(name, set()))
    summary = {
        "functions": len(graph.functions),
        "edges": edge_count,
        "edge_pairs": len({(source, target)
                           for source, target, _kind in graph.edges}),
        "edges_by_kind": kind_counts,
        "tables": len(table_records),
        "table_edges": table_edges,
        "suspect_tables": sum(1 for record in table_records
                              if record["suspect"]),
        "leaves": leaves,
        "recursive_components": len(recursive),
        "functions_in_recursion": sum(len(members) for members in recursive),
        "indirect_only": indirect_only,
        "reach": reach_counts,
        "root_reach": root_counts,
        "coverage": sorted(coverage),
        "subsystems": len(subsystems),
        "unresolved_indirect_sites": len(graph.unresolved),
        "skipped_vector_edges": len(graph.skipped_artifacts),
        "analysis_report_functions": report_count,
    }

    document = {
        "summary": summary,
        "roots": {name: (value if isinstance(value, list) else [value])
                  for name, value in roots.items()},
        "most_called": top_called,
        "recursive_components": [members for members in recursive],
        "functions": records,
        "tables": table_records,
        "edges": graph.edge_records(),
    }

    directory = os.path.dirname(args.out)
    if directory:
        os.makedirs(directory, exist_ok=True)
    with open(args.out, "w", encoding="utf-8", newline="\n") as handle:
        json.dump(document, handle, separators=(",", ":"))
        handle.write("\n")

    lines = []
    lines.append(
        "callgraph: functions=%d edges=%d pairs=%d"
        % (len(graph.functions), edge_count, summary["edge_pairs"]))
    if report_note:
        lines.append("note: %s" % report_note)
    lines.append("edges by kind:")
    for kind in ALL_KINDS:
        lines.append("  %-14s %d" % (kind, kind_counts.get(kind, 0)))
    lines.append("roots:")
    for name in ("reset", "vblank", "hblank"):
        if name in roots:
            values = roots[name]
            if isinstance(values, int):
                values = [values]
            lines.append("  %-7s %s" % (
                name, " ".join("%06X" % value for value in values)))
    lines.append("reachability:")
    for name in sorted(reach_counts):
        lines.append("  %-18s %d" % (name, reach_counts[name]))
    for name in roots:
        lines.append("  from %-12s %d" % (name, root_counts[name]))
    lines.append("  indirect-only %d" % indirect_only)
    lines.append("leaves: %d" % leaves)
    lines.append(
        "recursive components: %d (functions %d)"
        % (len(recursive), summary["functions_in_recursion"]))
    lines.append("coverage runs: %s"
                 % (" ".join(sorted(coverage)) if coverage else "(none)"))
    for name in sorted(coverage):
        executed = sum(1 for record in records
                       if record["execution"].get(name)
                       and record["execution"][name]["executed"])
        lines.append("  %-8s functions executed %d" % (name, executed))
    if graph.unresolved:
        lines.append("unresolved indirect sites: %d" % len(graph.unresolved))
        for site in sorted(graph.unresolved):
            lines.append("  %06X" % site)
    if graph.skipped_artifacts:
        lines.append("vector-handler edges skipped as interrupt artifacts: %d"
                     % len(graph.skipped_artifacts))
        for source, target, kind, site in graph.skipped_artifacts:
            lines.append("  %s %06X -> %06X" % (kind, site, target))
    head_end = len(lines)
    lines.append("tables: %d (table edges %d)" % (
        len(table_records), table_edges))
    for record in table_records:
        lines.append(
            "  base=%06X entries=%d recovered=%d stride=%d encoding=%s "
            "kind=%s sites=%s name=%s"
            % (record["base"], record["entries"], record["recovered"],
               record["stride"], record["encoding"], record["kind"],
               ",".join("%06X" % site["site"] for site in record["sites"]),
               record["name"] or "-"))
    for record in table_records:
        if record["suspect"]:
            lines.append("suspect: table %06X %s"
                         % (record["base"], record["suspect"]))
    lines.append("")
    lines.append("50 most-called functions:")
    for item in top_called:
        execution = []
        for name in sorted(coverage):
            value = item["execution"].get(name)
            if value is None:
                execution.append("%s=ram" % name)
            else:
                execution.append("%s=%s" % (name, "yes" if value["executed"]
                                            else "no"))
        lines.append(
            "  %06X %-28s callers=%3d edges=%3d %s"
            % (item["address"], item["name"], item["callers"],
               item["incoming_edges"], " ".join(execution)))
    lines.append("")
    lines.append("recursive components:")
    for members in recursive:
        lines.append("  %s" % " ".join("%06X" % member for member in members))
    if not recursive:
        lines.append("  (none)")
    lines.append("")
    lines.append("functions:")
    for record in records:
        execution = []
        for name in sorted(coverage):
            value = record["execution"].get(name)
            if value is None:
                execution.append("%s=ram" % name)
            else:
                execution.append("%s=%s" % (name, "yes" if value["executed"]
                                            else "no"))
        bits = [
            "%06X" % record["address"],
            record["name"],
            "bytes=%d" % record["bytes"],
            "insns=%d" % record["instructions"],
            "depth=%s" % ("-" if record["depth_from_reset"] is None
                          else record["depth_from_reset"]),
            "reach=%s" % record["reach"],
            "callers=%d" % record["caller_count"],
            "callees=%d" % record["callee_count"],
        ]
        if record["subsystem"]:
            bits.append("subsystem=%s" % record["subsystem"])
        if record["indirect_only"]:
            bits.append("indirect-only")
        if record["leaf"]:
            bits.append("leaf")
        if record["scc_size"] > 1:
            bits.append("scc=%d" % record["scc_size"])
        elif record["self_recursive"]:
            bits.append("recursive")
        if record["vectors"]:
            shown = record["vectors"][:8]
            text = ",".join("%02X" % offset for offset in shown)
            if len(record["vectors"]) > len(shown):
                text += ",+%d" % (len(record["vectors"]) - len(shown))
            bits.append("vectors=%s" % text)
        bits.extend(execution)
        lines.append(" ".join(bits))
        for item in record["callees"]:
            append_edge_lines(lines, "->", item["to"], item)
        for item in record["callers"]:
            append_edge_lines(lines, "<-", item["from"], item)

    directory = os.path.dirname(args.txt)
    if directory:
        os.makedirs(directory, exist_ok=True)
    with open(args.txt, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")

    if not args.quiet:
        for line in lines[:head_end]:
            print(line)
        for record in table_records:
            if record["suspect"]:
                print("suspect: table %06X %s"
                      % (record["base"], record["suspect"]))
        for item in top_called[:10]:
            print("  %06X %-28s callers=%3d"
                  % (item["address"], item["name"], item["callers"]))
        if report_note:
            print("note: %s" % report_note)
        if failures:
            for failure in failures:
                print("FAIL: callgraph %s" % failure)
            return 1
        print("PASS: callgraph functions=%d edges=%d tables=%d table_edges=%d"
              % (len(graph.functions), edge_count, len(table_records),
                 table_edges))
    return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
