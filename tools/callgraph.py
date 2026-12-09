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
    from m68k.decode import format_insn
    from m68k.image import Image, mask
except Exception as error:
    print("FAIL: callgraph (cannot import tools/m68k: %s)" % error)
    sys.exit(1)

CALL_KINDS = ("call", "tail")
INDIRECT_KINDS = ("call-table", "jump-table", "call-indirect", "jump-indirect")
ALL_KINDS = CALL_KINDS + INDIRECT_KINDS
KIND_ORDER = {kind: index for index, kind in enumerate(ALL_KINDS)}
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

    def _edge(self, source, target, kind, site):
        target = mask(target)
        if source not in self.functions:
            self.bad_sources.append((source, target, kind, site))
            return
        if target not in self.functions:
            self.bad_targets.append((source, target, kind, site))
            return
        key = (source, target, kind)
        self.edges.setdefault(key, set()).add(site)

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
        for target in table.targets:
            self._edge(entry, target, kind, addr)
            indirect_targets.add(mask(target))

    def edge_records(self):
        records = []
        for (source, target, kind), sites in self.edges.items():
            records.append({
                "from": source,
                "to": target,
                "kind": kind,
                "sites": sorted(sites),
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
    args = parser.parse_args(argv)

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
                     graph.edges[(entry, target, kind)] for kind in set(kinds)]))}
                for target, kinds in sorted(callees.items())
            ],
            "callers": [
                {"from": source, "kinds": sorted(set(kinds),
                                                 key=KIND_ORDER.get),
                 "sites": sorted(set().union(*[
                     graph.edges[(source, entry, kind)] for kind in set(kinds)]))}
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
            lines.append("  -> %06X %s" % (item["to"], ",".join(item["kinds"])))
        for item in record["callers"]:
            lines.append("  <- %06X %s" % (item["from"], ",".join(item["kinds"])))

    directory = os.path.dirname(args.txt)
    if directory:
        os.makedirs(directory, exist_ok=True)
    with open(args.txt, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")

    if not args.quiet:
        for line in lines[:lines.index("50 most-called functions:")]:
            print(line)
        for item in top_called[:10]:
            print("  %06X %-28s callers=%3d"
                  % (item["address"], item["name"], item["callers"]))
        if report_note:
            print("note: %s" % report_note)
        if failures:
            for failure in failures:
                print("FAIL: callgraph %s" % failure)
            return 1
        print("PASS: callgraph functions=%d edges=%d"
              % (len(graph.functions), edge_count))
    return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
