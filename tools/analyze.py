#!/usr/bin/env python3
"""Find every 68000 function in the game image and report what is left over.

    python3 tools/analyze.py --rom rom/ristar.md --db db \
        --out build/gen/analysis.json --report build/gen/analysis_report.txt \
        --coverage build/ref/idle --coverage build/ref/level1 \
        --used-ops build/gen/used_ops.txt
"""

import argparse
import json
import os
import shutil
import sys
import tempfile

try:
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from m68k.analysis import Analysis, analyze
    from m68k.image import Image
except Exception as error:
    print("FAIL: analyze (cannot import tools/m68k: %s)" % error)
    sys.exit(1)

MAX_MISSING = 50
MAX_RETURN_EDGES = 30


def _read_coverage(run_dir):
    path = os.path.join(run_dir, "coverage.bin")
    try:
        with open(path, "rb") as handle:
            return handle.read()
    except FileNotFoundError:
        return None


def _read_edges(run_dir):
    path = os.path.join(run_dir, "edges.txt")
    try:
        with open(path, "r", encoding="utf-8") as handle:
            lines = handle.read().splitlines()
    except FileNotFoundError:
        return None
    edges = []
    for line in lines:
        if not line.strip():
            continue
        fields = line.split()
        if len(fields) != 3:
            continue
        kind, source, target = fields
        edges.append((kind, int(source, 16) & 0xFFFFFF, int(target, 16) & 0xFFFFFF))
    return edges


def _run_name(run_dir):
    return os.path.basename(os.path.normpath(run_dir))


def _observed_targets(analysis, site):
    return {
        target & 0xFFFFFF
        for kind, target in analysis.indirect.get(site, ())
        if kind in ("j", "c")
    }


def _jump_table_report(analysis):
    lines = []
    failures = []
    tables = analysis.jump_tables
    classes = analysis.indirect_classes
    entries = sum(len(table.targets) for table in tables.values())
    observed_missing = 0
    recovered_new = 0
    for site, table in tables.items():
        observed = _observed_targets(analysis, site)
        recovered = set(table.targets)
        observed_missing += len(observed - recovered)
        recovered_new += len(recovered - observed)
    lines.append(
        "jump tables: sites=%d recovered=%d entries=%d"
        % (len(classes), len(tables), entries)
    )
    lines.append("jump tables observed-not-recovered: %d" % observed_missing)
    lines.append("jump tables recovered-not-observed: %d" % recovered_new)
    unrecovered = [site for site in sorted(classes) if site not in tables]
    lines.append("indirect sites without static recovery: %d" % len(unrecovered))
    for site in unrecovered:
        lines.append(
            "  %06X class=%s observed=%d"
            % (site, classes[site], len(_observed_targets(analysis, site)))
        )
    if observed_missing:
        failures.append(
            "%d jump table targets observed but not recovered" % observed_missing
        )
    return lines, failures


def _return_addresses(analysis):
    addresses = set()
    for function in analysis.functions.values():
        for insn in function.insns.values():
            if insn.flow in ("call", "callind"):
                addresses.add(insn.addr + insn.length)
    return addresses


def build_report(analysis, coverage_runs):
    lines = []
    failures = []
    functions = analysis.functions
    rom_size = analysis.image.rom_size()
    header = min(0x200, rom_size)

    lines.append("functions: %d" % len(functions))
    lines.append("instructions: %d" % len(analysis.instruction_starts))
    lines.append(
        "duplicated instructions: %d" % analysis.duplicated_instruction_count()
    )

    code_bytes = 0
    code_header = 0
    for addr in range(rom_size):
        if analysis.code_map[addr]:
            code_bytes += 1
            if addr < header:
                code_header += 1
    code_body = code_bytes - code_header
    unknown = rom_size - header - code_body
    lines.append(
        "rom bytes: total=%d code=%d vectors+header=%d unknown=%d"
        % (rom_size, code_bytes, header, unknown)
    )
    if rom_size:
        lines.append(
            "rom bytes percent: code=%.1f%% vectors+header=%.1f%% unknown=%.1f%%"
            % (
                100.0 * code_bytes / rom_size,
                100.0 * header / rom_size,
                100.0 * unknown / rom_size,
            )
        )
    else:
        lines.append(
            "rom bytes percent: code=0.0% vectors+header=0.0% unknown=0.0%"
        )

    lines.append(
        "tail calls: %d"
        % sum(len(function.tail_calls) for function in functions.values())
    )

    unresolved = analysis.unresolved_indirect_sites
    lines.append("unresolved indirect sites: %d" % len(unresolved))
    for addr in sorted(unresolved):
        lines.append("  %06X  %s" % (addr, analysis.describe(addr)))

    external = analysis.external_targets
    lines.append("external targets: %d" % len(external))
    for source, target in sorted(external):
        lines.append("  %06X -> %06X  %s" % (source, target, analysis.describe(source)))

    illegal = analysis.illegal_reached
    lines.append("illegal reached: %d" % len(illegal))
    for addr in sorted(illegal):
        lines.append("  %06X  %s" % (addr, analysis.describe(addr)))

    overlaps = analysis.overlaps
    lines.append("overlaps: %d" % len(overlaps))
    for addr in sorted(overlaps):
        length, conflict = overlaps[addr]
        lines.append(
            "  %06X  %s (conflicts with instruction at %06X)"
            % (addr, analysis.describe(addr), conflict)
        )

    if illegal:
        failures.append("%d illegal reached" % len(illegal))
    if overlaps:
        failures.append("%d overlaps" % len(overlaps))

    table_lines, table_failures = _jump_table_report(analysis)
    lines.extend(table_lines)
    failures.extend(table_failures)

    return_addresses = None
    for run_dir in coverage_runs:
        name = _run_name(run_dir)
        coverage = _read_coverage(run_dir)
        if coverage is None:
            lines.append("coverage %s: executed instruction starts=0 found=0 missing=0" % name)
            lines.append("  (no coverage.bin)")
            continue
        executed = [addr for addr, count in enumerate(coverage) if count]
        missing = [addr for addr in executed if addr not in analysis.instruction_starts]
        found = len(executed) - len(missing)
        lines.append(
            "coverage %s: executed instruction starts=%d found=%d missing=%d"
            % (name, len(executed), found, len(missing))
        )
        for addr in missing[:MAX_MISSING]:
            lines.append("  %06X" % addr)
        if len(missing) > MAX_MISSING:
            lines.append("  ... %d more" % (len(missing) - MAX_MISSING))
        starts = [addr for addr in analysis.instruction_starts if addr < rom_size]
        never = sum(1 for addr in starts if addr >= len(coverage) or not coverage[addr])
        lines.append("static instructions never executed in %s: %d" % (name, never))
        if missing:
            failures.append("coverage %s: %d missing" % (name, len(missing)))

        edges = _read_edges(run_dir)
        if edges is None:
            continue
        if return_addresses is None:
            return_addresses = _return_addresses(analysis)
        returns = sorted({(source, target) for kind, source, target in edges if kind == "r"})
        strays = [edge for edge in returns if edge[1] not in return_addresses]
        lines.append("return edges not after a call: %d" % len(strays))
        for source, target in strays[:MAX_RETURN_EDGES]:
            lines.append("  %06X %06X" % (source, target))
        if len(strays) > MAX_RETURN_EDGES:
            lines.append("  ... %d more" % (len(strays) - MAX_RETURN_EDGES))
        rtes = {(source, target) for kind, source, target in edges if kind == "e"}
        bad_rtes = [
            edge for edge in rtes if edge[1] not in analysis.instruction_starts
        ]
        lines.append("rte edges not at an instruction start: %d" % len(bad_rtes))

    return lines, failures


def write_if_changed(path, text):
    """Write text only when it differs, keeping the time stamp of unchanged files.

    The web check rejects a wasm module when any file under build/gen is newer,
    so rewriting an identical analysis output would make the module look stale.
    """
    try:
        with open(path, "r", encoding="utf-8", newline="") as handle:
            if handle.read() == text:
                return
    except FileNotFoundError:
        pass
    directory = os.path.dirname(path)
    if directory:
        os.makedirs(directory, exist_ok=True)
    temporary = path + ".tmp"
    with open(temporary, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(text)
    os.replace(temporary, path)


def write_used_ops(analysis, coverage_runs, path):
    static = {}
    for addr in analysis.instruction_starts:
        op = analysis.insn_at(addr).op
        static[op] = static.get(op, 0) + 1
    executed = set()
    for run_dir in coverage_runs:
        coverage = _read_coverage(run_dir)
        if coverage is None:
            continue
        for addr, count in enumerate(coverage):
            if count:
                executed.add(addr)
    dynamic = {}
    for addr in executed:
        if not analysis.image.contains(addr):
            continue
        op = analysis.insn_at(addr).op
        dynamic[op] = dynamic.get(op, 0) + 1
    names = set(static) | set(dynamic)
    order = sorted(names, key=lambda op: (-static.get(op, 0), op))
    text = "".join(
        "%s %d %d\n" % (op, static.get(op, 0), dynamic.get(op, 0)) for op in order
    )
    write_if_changed(path, text)


RTS = b"\x4e\x75"
RTE = b"\x4e\x73"
NOP = b"\x4e\x71"
JMP_A0 = b"\x4e\xd0"
JSR_A0 = b"\x4e\x90"
JMP_A1 = b"\x4e\xd1"
JSR_A1 = b"\x4e\x91"
LEA_A1 = b"\x43\xf9"
MOVEA_INDEX_A1 = b"\x22\x71\x00\x00"
MOVE_W_INDEX_D0 = b"\x30\x31\x00\x00"
ADDA_W_INDEX_A1 = b"\xd2\xf1\x00\x00"
ADDA_L_D0_A1 = b"\xd3\xc0"
ADD_W_D0 = b"\xd0\x40"
LSL_W_1_D0 = b"\xe3\x48"
MOVEQ_D0 = b"\x70\x00"
MOVE_B_A0_D0 = b"\x10\x10"


def _lea_a1(target):
    return LEA_A1 + target.to_bytes(4, "big")


def _pc_jump(addr, base):
    displacement = base - (addr + 2)
    assert -128 <= displacement <= 127
    return b"\x4e\xfb" + bytes((0x00, displacement & 0xFF))


def _dispatch_x4(addr):
    return MOVEQ_D0 + MOVE_B_A0_D0 + ADD_W_D0 + ADD_W_D0


def _bra_s_to(addr, target):
    return bytes((0x60, (target - (addr + 2)) & 0xFF))


def _jsr(target):
    return b"\x4e\xb9" + target.to_bytes(4, "big")


def _jmp(target):
    return b"\x4e\xf9" + target.to_bytes(4, "big")


def _bra_w(addr, target):
    displacement = (target - (addr + 2)) & 0xFFFF
    return bytes((0x60, 0x00, displacement >> 8, displacement & 0xFF))


def _build(chunks, size=0x1000, reset=0x200, vectors=None):
    data = bytearray(b"\x60\xfe" * (size // 2))
    data[0:4] = (0xFFFE00).to_bytes(4, "big")
    data[4:8] = reset.to_bytes(4, "big")
    for offset in range(8, 0x100, 4):
        data[offset:offset + 4] = (0x100).to_bytes(4, "big")
    for offset, target in (vectors or {}).items():
        data[offset:offset + 4] = target.to_bytes(4, "big")
    data[0x100:0x102] = RTE
    for addr, chunk in chunks.items():
        data[addr:addr + len(chunk)] = chunk
    image = Image()
    image.add_segment(0, bytes(data), "rom")
    return image


class _TestBed:
    def __init__(self):
        self.root = tempfile.mkdtemp(prefix="analyze-unit-")
        self.count = 0

    def db(self, entries=(), edges=(), names=None):
        self.count += 1
        path = os.path.join(self.root, "db%d" % self.count)
        os.makedirs(path)
        with open(os.path.join(path, "entries.txt"), "w", encoding="utf-8") as handle:
            for addr, note in entries:
                handle.write("%06X %s\n" % (addr, note))
        with open(os.path.join(path, "indirect.txt"), "w", encoding="utf-8") as handle:
            for kind, source, target in edges:
                handle.write("%s %06X %06X\n" % (kind, source, target))
        with open(os.path.join(path, "names.json"), "w", encoding="utf-8") as handle:
            json.dump({"functions": names or {}, "ram": {}}, handle)
        return path

    def path(self, name):
        return os.path.join(self.root, name)

    def close(self):
        shutil.rmtree(self.root, ignore_errors=True)


def _self_tests(bed):
    def reset_vector_is_entry():
        image = _build({0x200: RTS})
        result = analyze(image, bed.db())
        assert 0x200 in result.functions
        assert [insn.op for insn in result.functions[0x200].insns.values()] == ["rts"]

    def exception_vector_is_entry():
        image = _build({0x200: RTS, 0x300: RTE}, vectors={0x60: 0x300})
        result = analyze(image, bed.db())
        assert 0x300 in result.functions
        assert [insn.op for insn in result.functions[0x300].insns.values()] == ["rte"]

    def call_discovery_to_fixed_point():
        image = _build({
            0x200: _jsr(0x400) + RTS,
            0x400: _jsr(0x500) + RTS,
            0x500: RTS,
        })
        result = analyze(image, bed.db())
        for entry in (0x200, 0x400, 0x500):
            assert entry in result.functions, "missing entry %06X" % entry
        assert result.functions[0x200].calls == [0x400]
        assert result.functions[0x400].calls == [0x500]
        assert result.functions[0x200].tail_calls == []

    def fallthrough_into_entry_is_tail_call():
        db = bed.db(entries=[(0x300, "caller")])
        image = _build({
            0x200: NOP + NOP,
            0x204: RTS,
            0x300: _jsr(0x204) + RTS,
        })
        result = analyze(image, db)
        function = result.functions[0x200]
        assert list(function.insns) == [0x200, 0x202]
        assert function.tail_calls == [0x204]
        assert [insn.op for insn in result.functions[0x204].insns.values()] == ["rts"]

    def shared_tail_is_duplicated():
        db = bed.db(entries=[(0x300, "second entry")])
        image = _build({
            0x200: _bra_w(0x200, 0x400),
            0x300: _bra_w(0x300, 0x400),
            0x400: b"\x70\x00" + RTS,
        })
        result = analyze(image, db)
        assert 0x300 in result.functions
        assert 0x400 in result.functions[0x200].insns
        assert 0x400 in result.functions[0x300].insns
        assert result.duplicated_instruction_count() == 2
        assert set(result.duplicated) == {0x400, 0x402}

    def segment_reached_by_word_jump():
        image = _build({0x200: b"\x4e\xf8\x90\x00"})
        image.add_segment(0x1FF9000, RTS, "ram_code")
        result = analyze(image, bed.db())
        function = result.functions[0x200]
        assert list(function.insns) == [0x200]
        assert function.tail_calls == [0xFF9000]
        assert [insn.op for insn in result.functions[0xFF9000].insns.values()] == ["rts"]
        assert image.contains(0xFFFF9000)
        assert image.segment_of(0xFFFF9000).name == "ram_code"
        assert result.external_targets == {}

    def segment_crossing_transfer_is_an_entry():
        branch = b"\x64\x00\x0d\xfe"
        db = bed.db(entries=[(0xFFE, "falls into the segment")])
        image = _build({
            0x200: branch + RTS,
            0xFFE: NOP,
        })
        image.add_segment(0x1000, RTS, "tail")
        result = analyze(image, db)
        assert list(result.functions[0x200].insns) == [0x200, 0x204]
        assert result.functions[0x200].tail_calls == [0x1000]
        assert [insn.op for insn in result.functions[0x1000].insns.values()] == ["rts"]
        assert list(result.functions[0xFFE].insns) == [0xFFE]
        assert result.functions[0xFFE].tail_calls == [0x1000]

    def unresolved_indirect_site_is_reported():
        image = _build({0x200: JMP_A0})
        result = analyze(image, bed.db())
        assert list(result.unresolved_indirect_sites) == [0x200]
        assert result.functions[0x200].tail_calls == []
        assert list(result.functions[0x200].insns) == [0x200]

    def indirect_jump_edge_is_resolved():
        db = bed.db(edges=[("j", 0x200, 0x400)])
        image = _build({0x200: JMP_A0, 0x400: RTS})
        result = analyze(image, db)
        assert 0x400 in result.functions
        assert result.functions[0x200].tail_calls == [0x400]
        assert result.unresolved_indirect_sites == {}

    def indirect_call_edge_is_resolved():
        db = bed.db(edges=[("c", 0x200, 0x400)])
        image = _build({0x200: JSR_A0 + RTS, 0x400: RTS})
        result = analyze(image, db)
        function = result.functions[0x200]
        assert function.calls == [0x400]
        assert 0x202 in function.insns

    def illegal_reached_is_reported():
        image = _build({0x200: b"\x4a\xfc"})
        result = analyze(image, bed.db())
        assert list(result.illegal_reached) == [0x200]
        assert result.functions[0x200].insns[0x200].op == "illegal"

    def external_targets_are_recorded():
        image = _build({
            0x200: _jsr(0x300) + _jmp(0xFFEA70),
            0x300: _jsr(0xFFEA70) + RTS,
        })
        result = analyze(image, bed.db())
        assert (0x206, 0xFFEA70) in result.external_targets
        assert (0x300, 0xFFEA70) in result.external_targets
        assert result.functions[0x300].calls == []

    def misaligned_instruction_is_an_overlap():
        db = bed.db(entries=[(0x300, "misaligned entry")])
        image = _build({
            0x200: b"\x20\x3c\x12\x34\x56\x78",
            0x300: _bra_w(0x300, 0x202),
        })
        result = analyze(image, db)
        assert 0x200 in result.overlaps or 0x202 in result.overlaps
        if 0x202 in result.overlaps:
            assert result.overlaps[0x202][1] == 0x200
        else:
            assert result.overlaps[0x200][1] == 0x202

    def code_map_marks_starts_and_continuations():
        image = _build({0x200: _jsr(0x400) + RTS, 0x400: RTS})
        result = analyze(image, bed.db())
        assert result.code_map[0x200] == 1
        assert result.code_map[0x201] == 2
        assert result.code_map[0x206] == 1

    def save_and_load_round_trip():
        image = _build({0x200: _jsr(0x400) + RTS, 0x400: RTS})
        result = analyze(image, bed.db())
        path = bed.path("analysis.json")
        result.save(path)
        loaded = Analysis.load(path, image)
        assert set(loaded.functions) == set(result.functions)
        for entry, function in result.functions.items():
            other = loaded.functions[entry]
            assert other.name == function.name
            assert list(other.insns) == list(function.insns)
            assert other.calls == function.calls
            assert other.tail_calls == function.tail_calls

    def database_names_are_used():
        db = bed.db(names={"000200": "boot"})
        image = _build({0x200: RTS})
        result = analyze(image, db)
        assert result.functions[0x200].name == "boot"

    def default_name_is_address():
        image = _build({0x200: RTS})
        result = analyze(image, bed.db())
        assert result.functions[0x200].name == "fn_000200"

    def signed_offset_table_bounded_by_lowest_target():
        site = 0x210
        code = (
            _lea_a1(0x300)
            + MOVEQ_D0
            + MOVE_B_A0_D0
            + ADD_W_D0
            + ADDA_W_INDEX_A1
            + JMP_A1
        )
        table = b"\x00\x08\x00\x10\x00\x10\x00\x10"
        image = _build({0x200: code, 0x300: table, 0x308: RTS, 0x310: RTS})
        result = analyze(image, bed.db())
        recovered = result.jump_tables[site]
        assert recovered.idiom == "a"
        assert recovered.base == 0x300
        assert recovered.targets == [0x308, 0x310, 0x310, 0x310]
        assert recovered.bound == "lowest target"
        assert {0x308, 0x310} <= set(result.functions)

    def unsigned_offset_table_bounded_by_lowest_target():
        site = 0x212
        code = (
            _lea_a1(0x300)
            + MOVEQ_D0
            + MOVE_B_A0_D0
            + ADD_W_D0
            + MOVE_W_INDEX_D0
            + ADDA_L_D0_A1
            + JMP_A1
        )
        table = b"\x00\x08\x00\x18\x00\x18"
        image = _build({0x200: code, 0x300: table, 0x308: RTS, 0x318: RTS})
        result = analyze(image, bed.db())
        recovered = result.jump_tables[site]
        assert recovered.idiom == "a"
        assert recovered.base == 0x300
        assert recovered.targets == [0x308, 0x318, 0x318]
        assert {0x308, 0x318} <= set(result.functions)

    def word_table_read_by_pcindex_jump():
        site = 0x204
        code = (
            b"\x32\x3b\x10\x06"
            + b"\x4e\xfb\x10\x02"
        )
        table = b"\x00\x08\x00\x0c\x00\x0c\x00\x0c"
        image = _build({0x200: code, 0x208: table, 0x210: RTS, 0x214: RTS})
        result = analyze(image, bed.db())
        recovered = result.jump_tables[site]
        assert recovered.idiom == "a"
        assert recovered.base == 0x208
        assert recovered.targets == [0x210, 0x214, 0x214, 0x214]

    def branch_table_scaled_by_four():
        site = 0x208
        code = _dispatch_x4(0x200) + _pc_jump(0x208, 0x20C)
        table = _bra_w(0x20C, 0x240) + _bra_w(0x210, 0x250) + NOP
        image = _build({0x200: code, 0x20C: table, 0x240: RTS, 0x250: RTS})
        result = analyze(image, bed.db())
        recovered = result.jump_tables[site]
        assert recovered.idiom == "b"
        assert recovered.stride == 4
        assert recovered.targets == [0x20C, 0x210]
        assert 0x240 in result.functions[0x20C].insns
        assert 0x250 in result.functions[0x210].insns

    def branch_table_of_words_scaled_by_two():
        site = 0x206
        code = _dispatch_x4(0x200)[:4] + LSL_W_1_D0 + _pc_jump(0x206, 0x20A)
        table = RTS + _bra_s_to(0x20C, 0x230) + _bra_s_to(0x20E, 0x230) + NOP
        image = _build({0x200: code, 0x20A: table, 0x230: RTS})
        result = analyze(image, bed.db())
        recovered = result.jump_tables[site]
        assert recovered.stride == 2
        assert recovered.targets == [0x20A, 0x20C, 0x20E]
        assert 0x230 in result.functions[0x20C].insns

    def long_address_table():
        site = 0x20A
        code = _lea_a1(0x300) + MOVEA_INDEX_A1 + JSR_A1
        table = (
            (0x400).to_bytes(4, "big")
            + (0x500).to_bytes(4, "big")
            + (0x600).to_bytes(4, "big")
            + (0x50001).to_bytes(4, "big")
        )
        image = _build({0x200: code, 0x300: table,
                        0x400: RTS, 0x500: RTS, 0x600: RTS})
        result = analyze(image, bed.db())
        recovered = result.jump_tables[site]
        assert recovered.idiom == "c"
        assert recovered.targets == [0x400, 0x500, 0x600]
        assert result.functions[0x200].calls == [0x400, 0x500, 0x600]

    def table_bounded_by_compare():
        site = 0x20A
        code = (
            b"\x0c\x40\x00\x02"
            + b"\x62\x1a"
            + ADD_W_D0
            + ADD_W_D0
            + _pc_jump(site, 0x20E)
        )
        table = (
            _bra_w(0x20E, 0x240)
            + _bra_w(0x212, 0x240)
            + _bra_w(0x216, 0x240)
            + _bra_w(0x21A, 0x240)
        )
        image = _build({0x200: code, 0x20E: table, 0x220: RTS, 0x240: RTS})
        result = analyze(image, bed.db())
        recovered = result.jump_tables[site]
        assert len(recovered.targets) == 3
        assert recovered.bound == "compare bound"

    def implausible_entry_ends_table():
        site = 0x208
        code = _dispatch_x4(0x200) + _pc_jump(site, 0x20C)
        table = (
            _bra_w(0x20C, 0x240)
            + _bra_w(0x210, 0x240)
            + _bra_w(0x214, 0x2000)
        )
        image = _build({0x200: code, 0x20C: table, 0x240: RTS})
        result = analyze(image, bed.db())
        recovered = result.jump_tables[site]
        assert recovered.targets == [0x20C, 0x210]
        assert recovered.bound == "implausible branch target"

    def nested_table_discovery_reaches_fixed_point():
        outer_site = 0x208
        inner_site = 0x308
        outer = _dispatch_x4(0x200) + _pc_jump(outer_site, 0x20C)
        inner = _dispatch_x4(0x300) + _pc_jump(inner_site, 0x30C)
        image = _build({
            0x200: outer,
            0x20C: _bra_w(0x20C, 0x240) + _bra_w(0x210, 0x300) + NOP,
            0x240: RTS,
            0x300: inner,
            0x30C: _bra_w(0x30C, 0x380) + NOP,
            0x380: RTS,
        })
        result = analyze(image, bed.db())
        assert result.jump_tables[outer_site].targets == [0x20C, 0x210]
        assert result.jump_tables[inner_site].targets == [0x30C]
        assert 0x300 in result.functions[0x210].insns
        assert 0x380 in result.functions[0x30C].insns

    def observed_target_missing_is_a_failure():
        site = 0x208
        code = _dispatch_x4(0x200) + _pc_jump(site, 0x20C)
        table = _bra_w(0x20C, 0x240) + _bra_w(0x210, 0x250) + NOP
        db = bed.db(edges=[("j", site, 0x20C), ("j", site, 0x260)])
        image = _build({
            0x200: code, 0x20C: table,
            0x240: RTS, 0x250: RTS, 0x260: RTS,
        })
        result = analyze(image, db)
        lines, failures = _jump_table_report(result)
        assert any("jump tables observed-not-recovered: 1" in line for line in lines)
        assert any("observed but not recovered" in failure for failure in failures)

    return [
        ("reset vector is an entry", reset_vector_is_entry),
        ("exception vector is an entry", exception_vector_is_entry),
        ("call discovery reaches a fixed point", call_discovery_to_fixed_point),
        ("fall-through into an entry is a tail call", fallthrough_into_entry_is_tail_call),
        ("shared tail is duplicated", shared_tail_is_duplicated),
        ("segment reached by jmp $9000.w", segment_reached_by_word_jump),
        ("segment crossing transfer is an entry", segment_crossing_transfer_is_an_entry),
        ("unresolved indirect site is reported", unresolved_indirect_site_is_reported),
        ("indirect jump edge is resolved", indirect_jump_edge_is_resolved),
        ("indirect call edge is resolved", indirect_call_edge_is_resolved),
        ("illegal reached is reported", illegal_reached_is_reported),
        ("external targets are recorded", external_targets_are_recorded),
        ("misaligned instruction is an overlap", misaligned_instruction_is_an_overlap),
        ("code map marks starts and continuations", code_map_marks_starts_and_continuations),
        ("save and load round trip", save_and_load_round_trip),
        ("database names are used", database_names_are_used),
        ("default name is the entry address", default_name_is_address),
        ("signed offset table bounded by lowest target", signed_offset_table_bounded_by_lowest_target),
        ("unsigned offset table bounded by lowest target", unsigned_offset_table_bounded_by_lowest_target),
        ("word table read by pcindex jump", word_table_read_by_pcindex_jump),
        ("branch table scaled by four", branch_table_scaled_by_four),
        ("branch table of words scaled by two", branch_table_of_words_scaled_by_two),
        ("long address table", long_address_table),
        ("table bounded by compare", table_bounded_by_compare),
        ("implausible entry ends table", implausible_entry_ends_table),
        ("nested table discovery reaches fixed point", nested_table_discovery_reaches_fixed_point),
        ("observed target missing is a failure", observed_target_missing_is_a_failure),
    ]


def run_self_tests():
    bed = _TestBed()
    failures = 0
    tests = _self_tests(bed)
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
        print("FAIL: check-analysis-unit %d of %d tests failed" % (failures, len(tests)))
        return 1
    print("PASS: check-analysis-unit")
    return 0


def main(argv):
    parser = argparse.ArgumentParser(prog="analyze.py", description="find 68000 functions")
    parser.add_argument("--rom")
    parser.add_argument("--db", default="db")
    parser.add_argument("--out")
    parser.add_argument("--report")
    parser.add_argument("--segment", action="append", default=[])
    parser.add_argument("--coverage", action="append", default=[])
    parser.add_argument("--used-ops")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args(argv)

    if args.self_test:
        return run_self_tests()
    if not args.rom or not args.out or not args.report:
        parser.error("--rom, --out and --report are required")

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

    result = analyze(image, args.db)
    lines, failures = build_report(result, args.coverage)
    if args.used_ops:
        write_used_ops(result, args.coverage, args.used_ops)
    write_if_changed(
        args.out, json.dumps(result.to_json(), separators=(",", ":")) + "\n"
    )

    if failures:
        lines.append("FAIL: analyze " + "; ".join(failures))
    else:
        lines.append("PASS: analyze")

    text = "\n".join(lines) + "\n"
    write_if_changed(args.report, text)
    sys.stdout.write(text)
    return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
