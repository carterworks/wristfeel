#!/usr/bin/env python3
"""Name database for RAM variables, overlay RAM names, functions, structures,
struct fields, ROM data symbols and deprecated aliases.

The database is six line-oriented files under db/names/.  Every write goes
through this tool so names, addresses, overlap rules and sorting stay valid;
parallel naming workers are serialised by an flock under build/.

    python3 tools/names.py add-var FFE5BC 1 decoder_save_flag \
        --evidence "004284 tests it and 00430A sets it to 1"
    python3 tools/names.py add-overlay gameplay_e_scratch FFE638 4 \
        e_record_pointer --evidence "<function> loads the pointer from FFE638"
    python3 tools/names.py add-rom 015F18 table - object_hotspot_table \
        --evidence "015ED6 loads it into a1 and indexes it by the frame"
    python3 tools/names.py check
    python3 tools/names.py export-header --out build/gen/names.h

docs/notes/names_format.md describes the files and the generated header.
"""

import argparse
import fcntl
import json
import os
import re
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ROM_END = 0x3FFFFF
RAM_START = 0xFF0000
RAM_END = 0xFFFFFF
ADDRESS_SPACE = 0x1000000

NAME_RE = re.compile(r"^[a-z][a-z0-9_]*$")
ADDR_RE = re.compile(r"^(?:0[xX]|\$)?([0-9a-fA-F]{1,6})$")
SIZE_RE = re.compile(r"^(\d+)(?:\*(\d+))?$")
EVIDENCE_ADDR_RE = re.compile(r"(?<![0-9A-Fa-f])[0-9A-Fa-f]{6}(?![0-9A-Fa-f])")

RESERVED_PREFIXES = ("fn_", "ram_")
RESERVED_SUFFIXES = ("_read", "_write", "_addr", "_size")
C_KEYWORDS = frozenset({
    "auto", "break", "case", "char", "const", "continue", "default", "do",
    "double", "else", "enum", "extern", "float", "for", "goto", "if",
    "inline", "int", "long", "register", "restrict", "return", "short",
    "signed", "sizeof", "static", "struct", "switch", "typedef", "union",
    "unsigned", "void", "volatile", "while", "_Bool", "_Complex",
    "_Imaginary", "bool", "true", "false", "NULL", "size_t", "ssize_t",
    "uint8_t", "uint16_t", "uint32_t", "uint64_t", "int8_t", "int16_t",
    "int32_t", "int64_t", "intptr_t", "uintptr_t",
})


ROM_KIND_SUFFIXES = {
    "jump-table": ("_table",),
    "table": ("_table", "_tables"),
    "script": ("_script", "_scripts"),
    "string": ("_text", "_string", "_strings"),
    "data": None,
}
BANNED_PREFIXES = ("obj_", "decoder_", "init_")
ROM_DERIVED_SUFFIXES = ("_size", "_count")


class NamesError(Exception):
    pass


def hex6(value):
    return "%06X" % value


def parse_address(text, what):
    match = ADDR_RE.match(text.strip())
    if not match:
        raise NamesError("invalid %s address '%s'" % (what, text))
    value = int(match.group(1), 16)
    if value > 0xFFFFFF:
        raise NamesError("%s address %s is outside the 24-bit address space"
                         % (what, hex6(value)))
    return value


def parse_size(text):
    match = SIZE_RE.match(text.strip())
    if not match:
        raise NamesError("invalid size '%s', want N or N*K" % text)
    count = int(match.group(1))
    element = int(match.group(2) or 1)
    if count <= 0 or element <= 0:
        raise NamesError("size must be positive")
    total = count * element
    if total > 0x10000:
        raise NamesError("size %d is larger than the 64 KiB work RAM" % total)
    return total, ("%d*%d" % (count, element) if match.group(2) else "%d" % total)


def parse_rom_size(text):
    text = text.strip()
    if text == "-":
        return None, None, "-"
    match = SIZE_RE.match(text)
    if not match:
        raise NamesError("invalid ROM size '%s', want -, N or N*K" % text)
    count = int(match.group(1))
    element = int(match.group(2) or 1)
    if count <= 0 or element <= 0:
        raise NamesError("ROM size must be positive")
    total = count * element
    if total > ROM_END + 1:
        raise NamesError("ROM size %d is larger than the cartridge space" % total)
    if match.group(2):
        return total, count, "%d*%d" % (count, element)
    return total, None, "%d" % total


def validate_rom_vocabulary(kind, name):
    if kind not in ROM_KIND_SUFFIXES:
        raise NamesError("invalid ROM kind '%s', want one of %s"
                         % (kind, ", ".join(sorted(ROM_KIND_SUFFIXES))))
    for prefix in BANNED_PREFIXES:
        if name.startswith(prefix):
            raise NamesError("ROM name '%s' uses the banned prefix '%s' "
                             "(docs/notes/names_review.md glossary)"
                             % (name, prefix))
    for suffix in ROM_DERIVED_SUFFIXES:
        if name.endswith(suffix):
            raise NamesError("ROM name '%s' uses the reserved suffix '%s' because "
                             "the exported header derives macros from the name"
                             % (name, suffix))
    suffixes = ROM_KIND_SUFFIXES[kind]
    if suffixes and not name.endswith(suffixes):
        raise NamesError("a %s name must end with %s, got '%s'"
                         % (kind, " or ".join(suffixes), name))


def parse_offset(text):
    try:
        value = int(text.strip(), 0)
    except ValueError:
        raise NamesError("invalid offset '%s'" % text)
    if value < 0 or value >= 0x10000:
        raise NamesError("offset %s is outside the structure" % text)
    return value


def validate_name(name, what):
    if not NAME_RE.match(name):
        raise NamesError(
            "invalid %s name '%s': use lower_snake_case, starting with a letter"
            % (what, name)
        )
    if name in C_KEYWORDS:
        raise NamesError("%s name '%s' is a C keyword" % (what, name))
    for prefix in RESERVED_PREFIXES:
        if name.startswith(prefix):
            raise NamesError("%s name '%s' uses the reserved prefix '%s'"
                             % (what, name, prefix))
    for suffix in RESERVED_SUFFIXES:
        if name.endswith(suffix):
            raise NamesError(
                "%s name '%s' uses the reserved suffix '%s' because the exported "
                "header derives macros from the name" % (what, name, suffix)
            )


def validate_evidence(text, what):
    text = " ".join(text.split())
    if not text:
        raise NamesError("%s needs evidence text" % what)
    if not EVIDENCE_ADDR_RE.search(text):
        raise NamesError(
            "%s evidence must name at least one 6-digit function or address, "
            "for example 004284" % what
        )
    return text


def read_text(path):
    try:
        with open(path, "r", encoding="utf-8", newline="") as handle:
            return handle.read()
    except FileNotFoundError:
        return None


def write_text(path, text):
    if read_text(path) == text:
        return False
    directory = os.path.dirname(path) or "."
    os.makedirs(directory, exist_ok=True)
    handle, temporary = tempfile.mkstemp(
        prefix="." + os.path.basename(path) + ".", dir=directory
    )
    try:
        with os.fdopen(handle, "w", encoding="utf-8", newline="\n") as stream:
            stream.write(text)
        umask = os.umask(0)
        os.umask(umask)
        os.chmod(temporary, 0o666 & ~umask)
        os.replace(temporary, path)
    except BaseException:
        try:
            os.unlink(temporary)
        except OSError:
            pass
        raise
    return True


def split_lines(text):
    return [] if text is None else text.splitlines()


class RamVar:
    __slots__ = ("addr", "size", "size_text", "name", "evidence")

    def __init__(self, addr, size, size_text, name, evidence):
        self.addr = addr
        self.size = size
        self.size_text = size_text
        self.name = name
        self.evidence = evidence


class Overlay:
    __slots__ = ("group", "addr", "size", "size_text", "name", "evidence")

    def __init__(self, group, addr, size, size_text, name, evidence):
        self.group = group
        self.addr = addr
        self.size = size
        self.size_text = size_text
        self.name = name
        self.evidence = evidence

    def key(self):
        return (self.group, self.addr)


class FuncName:
    __slots__ = ("addr", "name", "evidence")

    def __init__(self, addr, name, evidence):
        self.addr = addr
        self.name = name
        self.evidence = evidence


class Field:
    __slots__ = ("struct", "offset", "size", "size_text", "name", "evidence")

    def __init__(self, struct, offset, size, size_text, name, evidence):
        self.struct = struct
        self.offset = offset
        self.size = size
        self.size_text = size_text
        self.name = name
        self.evidence = evidence


class RomSym:
    __slots__ = ("addr", "kind", "size", "count", "size_text", "name",
                 "evidence")

    def __init__(self, addr, kind, size, count, size_text, name, evidence):
        self.addr = addr
        self.kind = kind
        self.size = size
        self.count = count
        self.size_text = size_text
        self.name = name
        self.evidence = evidence


class Alias:
    __slots__ = ("old", "new", "evidence")

    def __init__(self, old, new, evidence):
        self.old = old
        self.new = new
        self.evidence = evidence


class Names:
    def __init__(self):
        self.vars = {}
        self.overlays = {}
        self.funcs = {}
        self.structs = {}
        self.fields = {}
        self.roms = {}
        self.aliases = {}

    def copy(self):
        result = Names()
        result.vars = dict(self.vars)
        result.overlays = dict(self.overlays)
        result.funcs = dict(self.funcs)
        result.structs = dict(self.structs)
        result.fields = dict(self.fields)
        result.roms = dict(self.roms)
        result.aliases = dict(self.aliases)
        return result


def paths(db):
    return {
        "ram": os.path.join(db, "ram.txt"),
        "overlays": os.path.join(db, "overlays.txt"),
        "functions": os.path.join(db, "functions.txt"),
        "structs": os.path.join(db, "structs.txt"),
        "rom": os.path.join(db, "rom.txt"),
        "aliases": os.path.join(db, "aliases.txt"),
    }


def validate_group(group):
    if not NAME_RE.match(group):
        raise NamesError("invalid overlay group '%s': use lower_snake_case, "
                         "starting with a letter" % group)
    return group


def parse_overlay_declaration(group, address, size_text, name, evidence):
    validate_group(group)
    addr = parse_address(address, "overlay")
    size, size_text = parse_size(size_text)
    validate_name(name, "overlay")
    evidence = validate_evidence(evidence, "overlay")
    if addr < RAM_START or addr > RAM_END:
        raise NamesError("overlay address %s is outside the work RAM"
                         % hex6(addr))
    if addr + size > ADDRESS_SPACE:
        raise NamesError("overlay %s runs past the address space" % hex6(addr))
    return Overlay(group, addr, size, size_text, name, evidence)


def read_names(db, strict=True):
    names = Names()
    errors = []

    def fail(path, number, message):
        if strict:
            errors.append(NamesError("%s:%d: %s" % (path, number, message)))
        else:
            raise NamesError("%s:%d: %s" % (path, number, message))

    ram_path = paths(db)["ram"]
    previous_ram = None
    for number, line in enumerate(split_lines(read_text(ram_path)), 1):
        if not line.strip():
            fail(ram_path, number, "blank line")
            continue
        fields = line.split(None, 3)
        if len(fields) != 4:
            fail(ram_path, number, "expected ADDR SIZE NAME EVIDENCE")
            continue
        try:
            addr = parse_address(fields[0], "ram")
            size, size_text = parse_size(fields[1])
            validate_name(fields[2], "ram")
            evidence = validate_evidence(fields[3], "ram")
        except NamesError as error:
            fail(ram_path, number, str(error))
            continue
        if addr < RAM_START or addr > RAM_END:
            fail(ram_path, number, "ram address %s is outside the work RAM"
                 % hex6(addr))
            continue
        if addr + size > ADDRESS_SPACE:
            fail(ram_path, number, "variable %s runs past the address space"
                 % hex6(addr))
            continue
        if addr in names.vars:
            fail(ram_path, number, "duplicate ram address %s" % hex6(addr))
            continue
        if previous_ram is not None and addr < previous_ram:
            fail(ram_path, number, "ram entries not sorted by address")
            continue
        previous_ram = addr
        names.vars[addr] = RamVar(addr, size, size_text, fields[2], evidence)

    overlay_path = paths(db)["overlays"]
    previous_overlay = None
    for number, line in enumerate(split_lines(read_text(overlay_path)), 1):
        if not line.strip():
            fail(overlay_path, number, "blank line")
            continue
        fields = line.split(None, 4)
        if len(fields) != 5:
            fail(overlay_path, number, "expected GROUP ADDR SIZE NAME EVIDENCE")
            continue
        try:
            overlay = parse_overlay_declaration(*fields)
        except NamesError as error:
            fail(overlay_path, number, str(error))
            continue
        if overlay.key() in names.overlays:
            fail(overlay_path, number, "duplicate overlay %s %s"
                 % (overlay.group, hex6(overlay.addr)))
            continue
        if previous_overlay is not None and overlay.key() < previous_overlay:
            fail(overlay_path, number,
                 "overlay entries not sorted by group and address")
            continue
        previous_overlay = overlay.key()
        names.overlays[overlay.key()] = overlay

    func_path = paths(db)["functions"]
    previous_function = None
    for number, line in enumerate(split_lines(read_text(func_path)), 1):
        if not line.strip():
            fail(func_path, number, "blank line")
            continue
        fields = line.split(None, 2)
        if len(fields) != 3:
            fail(func_path, number, "expected ADDR NAME EVIDENCE")
            continue
        try:
            addr = parse_address(fields[0], "function")
            validate_name(fields[1], "function")
            evidence = validate_evidence(fields[2], "function")
        except NamesError as error:
            fail(func_path, number, str(error))
            continue
        if addr % 2:
            fail(func_path, number, "function address %s is odd" % hex6(addr))
            continue
        if addr in names.funcs:
            fail(func_path, number, "duplicate function address %s" % hex6(addr))
            continue
        if previous_function is not None and addr < previous_function:
            fail(func_path, number, "function entries not sorted by address")
            continue
        previous_function = addr
        names.funcs[addr] = FuncName(addr, fields[1], evidence)

    struct_path = paths(db)["structs"]
    previous_struct = None
    previous_field = None
    seen_field = False
    for number, line in enumerate(split_lines(read_text(struct_path)), 1):
        if not line.strip():
            fail(struct_path, number, "blank line")
            continue
        if line.startswith("struct "):
            fields = line.split()
            if len(fields) != 2:
                fail(struct_path, number, "expected 'struct NAME'")
                continue
            try:
                validate_name(fields[1], "struct")
            except NamesError as error:
                fail(struct_path, number, str(error))
                continue
            if fields[1] in names.structs:
                fail(struct_path, number, "duplicate structure '%s'" % fields[1])
                continue
            if seen_field:
                fail(struct_path, number, "struct lines must come before field lines")
                continue
            if previous_struct is not None and fields[1] < previous_struct:
                fail(struct_path, number, "structures not sorted by name")
                continue
            previous_struct = fields[1]
            names.structs[fields[1]] = fields[1]
            continue
        if line.startswith("field "):
            fields = line.split(None, 5)
            if len(fields) != 6:
                fail(struct_path, number,
                     "expected 'field STRUCT OFFSET SIZE NAME EVIDENCE'")
                continue
            try:
                offset = parse_offset(fields[2])
                size, size_text = parse_size(fields[3])
                validate_name(fields[1], "struct")
                validate_name(fields[4], "field")
                evidence = validate_evidence(fields[5], "field")
            except NamesError as error:
                fail(struct_path, number, str(error))
                continue
            seen_field = True
            if fields[1] not in names.structs:
                fail(struct_path, number,
                     "field for undeclared structure '%s'" % fields[1])
                continue
            key = (fields[1], fields[4])
            if key in names.fields:
                fail(struct_path, number,
                     "duplicate field '%s' in structure '%s'" % key)
                continue
            order = (fields[1], offset)
            if previous_field is not None and order < previous_field:
                fail(struct_path, number,
                     "fields not sorted by structure and offset")
                continue
            previous_field = order
            names.fields[key] = Field(
                fields[1], offset, size, size_text, fields[4], evidence
            )
            continue
        fail(struct_path, number, "expected 'struct NAME' or 'field ...'")

    rom_path = paths(db)["rom"]
    previous_rom = None
    for number, line in enumerate(split_lines(read_text(rom_path)), 1):
        if not line.strip():
            fail(rom_path, number, "blank line")
            continue
        fields = line.split(None, 4)
        if len(fields) != 5:
            fail(rom_path, number, "expected ADDR KIND SIZE NAME EVIDENCE")
            continue
        try:
            addr = parse_address(fields[0], "rom")
            size, count, size_text = parse_rom_size(fields[2])
            validate_name(fields[3], "rom")
            validate_rom_vocabulary(fields[1], fields[3])
            evidence = validate_evidence(fields[4], "rom")
        except NamesError as error:
            fail(rom_path, number, str(error))
            continue
        if addr > ROM_END or (size is not None and addr + size > ROM_END + 1):
            fail(rom_path, number, "rom symbol %s is outside the cartridge space"
                 % hex6(addr))
            continue
        if addr in names.roms:
            fail(rom_path, number, "duplicate rom address %s" % hex6(addr))
            continue
        if previous_rom is not None and addr < previous_rom:
            fail(rom_path, number, "rom entries not sorted by address")
            continue
        previous_rom = addr
        names.roms[addr] = RomSym(addr, fields[1], size, count, size_text,
                                  fields[3], evidence)

    alias_path = paths(db)["aliases"]
    previous_alias = None
    for number, line in enumerate(split_lines(read_text(alias_path)), 1):
        if not line.strip():
            fail(alias_path, number, "blank line")
            continue
        fields = line.split(None, 2)
        if len(fields) != 3:
            fail(alias_path, number, "expected OLD NEW EVIDENCE")
            continue
        try:
            if not NAME_RE.match(fields[0]):
                raise NamesError("invalid alias name '%s'" % fields[0])
            validate_name(fields[1], "alias target")
            evidence = validate_evidence(fields[2], "alias")
        except NamesError as error:
            fail(alias_path, number, str(error))
            continue
        if fields[0] in names.aliases:
            fail(alias_path, number, "duplicate alias '%s'" % fields[0])
            continue
        if previous_alias is not None and fields[0] < previous_alias:
            fail(alias_path, number, "aliases not sorted by old name")
            continue
        previous_alias = fields[0]
        names.aliases[fields[0]] = Alias(fields[0], fields[1], evidence)

    if errors:
        raise NamesError("\n".join(str(error) for error in errors))
    return names


def format_names(names):
    ram_lines = ["%s %s %s %s\n" % (
        hex6(var.addr), var.size_text, var.name, var.evidence
    ) for var in sorted(names.vars.values(), key=lambda item: item.addr)]
    overlay_lines = ["%s %s %s %s %s\n" % (
        overlay.group, hex6(overlay.addr), overlay.size_text, overlay.name,
        overlay.evidence
    ) for overlay in sorted(names.overlays.values(), key=Overlay.key)]
    func_lines = ["%s %s %s\n" % (
        hex6(func.addr), func.name, func.evidence
    ) for func in sorted(names.funcs.values(), key=lambda item: item.addr)]
    struct_lines = ["struct %s\n" % name for name in sorted(names.structs)]
    field_lines = ["field %s 0x%02X %s %s %s\n" % (
        field.struct, field.offset, field.size_text, field.name, field.evidence
    ) for field in sorted(
        names.fields.values(), key=lambda item: (item.struct, item.offset)
    )]
    rom_lines = ["%s %s %s %s %s\n" % (
        hex6(rom.addr), rom.kind, rom.size_text, rom.name, rom.evidence
    ) for rom in sorted(names.roms.values(), key=lambda item: item.addr)]
    alias_lines = ["%s %s %s\n" % (alias.old, alias.new, alias.evidence)
                   for alias in sorted(names.aliases.values(),
                                       key=lambda item: item.old)]
    return (ram_lines, func_lines, struct_lines + field_lines, rom_lines,
            alias_lines, overlay_lines)


def save_names(db, names):
    (ram_text, func_text, struct_text, rom_text, alias_text,
     overlay_text) = format_names(names)
    write_text(paths(db)["ram"], "".join(ram_text))
    write_text(paths(db)["functions"], "".join(func_text))
    write_text(paths(db)["structs"], "".join(struct_text))
    if rom_text or os.path.exists(paths(db)["rom"]):
        write_text(paths(db)["rom"], "".join(rom_text))
    if alias_text or os.path.exists(paths(db)["aliases"]):
        write_text(paths(db)["aliases"], "".join(alias_text))
    if overlay_text or os.path.exists(paths(db)["overlays"]):
        write_text(paths(db)["overlays"], "".join(overlay_text))


class Lock:
    def __init__(self, path):
        self.path = path

    def __enter__(self):
        directory = os.path.dirname(self.path)
        if directory:
            os.makedirs(directory, exist_ok=True)
        self.handle = open(self.path, "a+", encoding="utf-8")
        fcntl.flock(self.handle.fileno(), fcntl.LOCK_EX)
        return self

    def __exit__(self, *info):
        fcntl.flock(self.handle.fileno(), fcntl.LOCK_UN)
        self.handle.close()
        return False


def load_analysis_entries(args):
    if args.analysis and os.path.exists(args.analysis):
        try:
            with open(args.analysis, "r", encoding="utf-8") as handle:
                data = json.load(handle)
        except ValueError as error:
            raise NamesError("%s: %s" % (args.analysis, error))
        entries = data.get("entries")
        if entries is None:
            entries = [item["entry"] for item in data.get("functions", ())]
        return {int(value) for value in entries}
    try:
        sys.path.insert(0, os.path.join(ROOT, "tools"))
        from m68k.analysis import analyze
        from m68k.image import Image
    except Exception as error:
        raise NamesError("cannot import the analysis: %s" % error)
    try:
        image = Image.from_rom(args.rom)
        for spec in args.segment:
            fields = spec.split(":")
            if len(fields) not in (2, 3):
                raise NamesError("--segment needs BASE:FILE[:NAME], got %r" % spec)
            with open(fields[1], "rb") as handle:
                data = handle.read()
            image.add_segment(int(fields[0], 16), data,
                              fields[2] if len(fields) == 3 else fields[1])
        return set(analyze(image, args.analysis_db).functions)
    except OSError as error:
        raise NamesError("cannot run the analysis: %s" % error)


def load_profile(path):
    if not path:
        return None
    if not os.path.exists(path):
        raise NamesError("no access profile at %s; run ./dev ram-profile first"
                         % path)
    try:
        with open(path, "r", encoding="utf-8") as handle:
            return json.load(handle)
    except ValueError as error:
        raise NamesError("%s: %s" % (path, error))


def profile_conflicts(profile, addr, size):
    if profile is None:
        return []
    conflicts = []
    for key, record in profile.get("ram", {}).items():
        at = int(key, 16)
        for use in record.get("uses", ()):
            function, pc, kind, access_size = use
            if kind == "address":
                continue
            if at >= addr + size or addr >= at + access_size:
                continue
            inside = at >= addr and at + access_size <= addr + size
            if not inside:
                conflicts.append(
                    "%s:%s %s %d bytes at %s" % (
                        function, pc, kind, access_size, hex6(at)
                    )
                )
    return conflicts


def field_has_accessor(field):
    return field.size in HEADER_ACCESS and "*" not in field.size_text


def var_suffixes(var):
    suffixes = ["", "_size"]
    if var.size in HEADER_ACCESS:
        suffixes += ["_read", "_write"]
    return suffixes


def rom_suffixes(rom):
    suffixes = [""]
    if rom.size is not None:
        suffixes.append("_size")
    if rom.count is not None:
        suffixes.append("_count")
    return suffixes


def entry_by_name(names, name):
    for var in names.vars.values():
        if var.name == name:
            return "ram", var
    for overlay in names.overlays.values():
        if overlay.name == name:
            return "overlay", overlay
    for func in names.funcs.values():
        if func.name == name:
            return "function", func
    for rom in names.roms.values():
        if rom.name == name:
            return "rom", rom
    for field in names.fields.values():
        if field_identifier(field) == name:
            return "field", field
    return None, None


def overlay_owner(overlay):
    return "overlay %s %s" % (overlay.group, hex6(overlay.addr))


def ranges_overlap(addr, size, other):
    return addr < other.addr + other.size and other.addr < addr + size


def field_identifier(field, name=None):
    return "%s_%s" % (field.struct, field.name if name is None else name)


def entry_suffixes(kind, item):
    if kind in ("ram", "overlay"):
        return var_suffixes(item)
    if kind == "function":
        return ["", "_addr"]
    if kind == "rom":
        return rom_suffixes(item)
    if kind == "field":
        return ["", "_read", "_write"] if field_has_accessor(item) else [""]
    return []


def exported_identifiers(names):
    result = []
    for var in names.vars.values():
        owner = "ram %s" % hex6(var.addr)
        result.extend((var.name + suffix, owner) for suffix in var_suffixes(var))
    for overlay in names.overlays.values():
        owner = overlay_owner(overlay)
        result.extend((overlay.name + suffix, owner)
                      for suffix in var_suffixes(overlay))
    for func in names.funcs.values():
        owner = "function %s" % hex6(func.addr)
        result.extend((func.name + suffix, owner) for suffix in ("", "_addr"))
    for field in names.fields.values():
        owner = "field %s.%s" % (field.struct, field.name)
        base = "%s_%s" % (field.struct, field.name)
        result.append((base, owner))
        if field_has_accessor(field):
            result.extend((base + suffix, owner)
                          for suffix in ("_read", "_write"))
    for name in names.structs:
        result.append(("%s_size" % name, "struct %s" % name))
    for rom in names.roms.values():
        owner = "rom %s" % hex6(rom.addr)
        result.extend((rom.name + suffix, owner) for suffix in rom_suffixes(rom))
    for alias in names.aliases.values():
        kind, item = entry_by_name(names, alias.new)
        owner = "alias %s" % alias.old
        result.extend((alias.old + suffix, owner)
                      for suffix in entry_suffixes(kind, item) or [""])
    return result


def collision_errors(names):
    errors = []
    owner_of = {}
    for identifier, owner in exported_identifiers(names):
        other = owner_of.get(identifier)
        if other is not None and other != owner:
            errors.append("exported macro '%s' collides between %s and %s"
                          % (identifier, other, owner))
        owner_of.setdefault(identifier, owner)
    return errors


def alias_errors(names):
    errors = []
    for alias in sorted(names.aliases.values(), key=lambda item: item.old):
        kind, _item = entry_by_name(names, alias.new)
        if kind is None:
            errors.append("alias %s points at '%s', which is not a variable, "
                          "function, ROM symbol or struct field identifier"
                          % (alias.old, alias.new))
        if alias.new in names.aliases:
            errors.append("alias %s points at another alias %s"
                          % (alias.old, alias.new))
    return errors


def load_analysis_data(path):
    if not path or not os.path.exists(path):
        return None
    try:
        with open(path, "r", encoding="utf-8") as handle:
            return json.load(handle)
    except ValueError as error:
        raise NamesError("%s: %s" % (path, error))


def instruction_spans(analysis):
    spans = set()
    for function in analysis.get("functions", ()):
        for start, length in function.get("insns", ()):
            spans.add((start, length))
    return sorted(spans)


def rom_errors(names, entries, analysis):
    import bisect
    if analysis is None:
        return ["ROM symbols are checked against build/gen/analysis.json, "
                "which is missing; run ./dev translate"]
    errors = []
    rom_bytes = None
    for segment in analysis.get("segments", ()):
        if segment.get("name") == "rom":
            rom_bytes = segment.get("base", 0) + segment.get("size", 0)
    spans = instruction_spans(analysis)
    starts = [start for start, _ in spans]
    tables = {}
    for table in analysis.get("jump_tables", ()):
        tables.setdefault(table["base"], []).append(table)
    ordered = sorted(names.roms.values(), key=lambda item: item.addr)
    previous = None
    for rom in ordered:
        label = "rom %s %s" % (hex6(rom.addr), rom.name)
        end = rom.addr + (rom.size or 1)
        if rom_bytes is not None and end > rom_bytes:
            errors.append("%s runs past the end of the ROM image (%s)"
                          % (label, hex6(rom_bytes)))
        if previous is not None:
            previous_end = previous.addr + (previous.size or 1)
            if rom.addr < previous_end:
                errors.append("%s overlaps rom %s %s"
                              % (label, hex6(previous.addr), previous.name))
        previous = rom
        if rom.addr in entries:
            errors.append("%s is a function entry; name code with add-func"
                          % label)
        index = bisect.bisect_right(starts, rom.addr) - 1
        if index >= 0 and spans[index][0] < rom.addr \
                < spans[index][0] + spans[index][1]:
            errors.append("%s starts inside the instruction at %s"
                          % (label, hex6(spans[index][0])))
        inside = bisect.bisect_left(starts, rom.addr)
        if inside < len(starts) and starts[inside] < end:
            errors.append("%s contains the decoded instruction at %s"
                          % (label, hex6(starts[inside])))
        element = (rom.size // rom.count) if rom.count else None
        if element and element > 1 and rom.addr % 2:
            errors.append("%s is an array of %d-byte entries at an odd address"
                          % (label, element))
        if rom.kind != "jump-table":
            continue
        found = [table for table in tables.get(rom.addr, ())
                 if table.get("kind") in ("long", "offset")]
        if not found:
            errors.append("%s: the analysis recovered no address or offset jump "
                          "table at this base" % label)
            continue
        stride = found[0]["stride"]
        recovered = max(len(table["targets"]) for table in found)
        if rom.size is not None:
            count = rom.count if rom.count else rom.size // stride
            if rom.size != count * stride:
                errors.append("%s: entries are %d bytes in the analysis, size %s "
                              "disagrees" % (label, stride, rom.size_text))
            elif count > recovered:
                errors.append("%s: %d entries, the analysis bounds the table "
                              "at %d" % (label, count, recovered))
    return errors


def check_names(names, entries, profile, analysis=None):
    errors = []
    owners = {}

    def claim(name, owner):
        other = owners.get(name)
        if other is not None and other != owner:
            errors.append("name '%s' is used by both %s and %s"
                          % (name, other, owner))
        owners[name] = owner

    for var in sorted(names.vars.values(), key=lambda item: item.addr):
        claim(var.name, "ram %s" % hex6(var.addr))
        ordered = sorted(names.vars.values(), key=lambda item: item.addr)
        for other in ordered:
            if other is var:
                continue
            if var.addr < other.addr + other.size and other.addr < var.addr + var.size:
                errors.append("variables %s and %s overlap"
                              % (hex6(var.addr), hex6(other.addr)))
                break

    ordered_overlays = sorted(names.overlays.values(), key=Overlay.key)
    for overlay in ordered_overlays:
        claim(overlay.name, overlay_owner(overlay))
        for other in ordered_overlays:
            if other is overlay or other.group != overlay.group:
                continue
            if ranges_overlap(overlay.addr, overlay.size, other):
                errors.append("overlays %s and %s of group %s overlap"
                              % (hex6(overlay.addr), hex6(other.addr),
                                 overlay.group))
                break

    for func in sorted(names.funcs.values(), key=lambda item: item.addr):
        claim(func.name, "function %s" % hex6(func.addr))
        if func.addr not in entries:
            errors.append("function %s is not a function entry of the analysis"
                          % hex6(func.addr))

    for name in names.structs:
        claim(name, "struct %s" % name)
        sibling = [field for field in names.fields.values()
                   if field.struct == name]
        ordered = sorted(sibling, key=lambda item: item.offset)
        for field in ordered:
            for other in ordered:
                if field is other:
                    continue
                if (field.offset < other.offset + other.size
                        and other.offset < field.offset + field.size):
                    errors.append("fields %s and %s of struct %s overlap"
                                  % (field.name, other.name, name))
                    break

    for field in sorted(names.fields.values(),
                        key=lambda item: (item.struct, item.offset)):
        owner = "field %s.%s" % (field.struct, field.name)
        if field.struct not in names.structs:
            errors.append("field %s belongs to unknown struct %s"
                          % (field.name, field.struct))
        if field.name in {other.name for other in names.fields.values()
                          if other.struct == field.struct and other is not field}:
            errors.append("field name '%s' is used twice in struct %s"
                          % (field.name, field.struct))

    for rom in sorted(names.roms.values(), key=lambda item: item.addr):
        claim(rom.name, "rom %s" % hex6(rom.addr))
    for alias in sorted(names.aliases.values(), key=lambda item: item.old):
        claim(alias.old, "alias %s" % alias.old)

    errors.extend(collision_errors(names))
    errors.extend(alias_errors(names))
    if names.roms:
        errors.extend(rom_errors(names, entries, analysis))

    if profile is not None:
        for var in names.vars.values():
            conflicts = profile_conflicts(profile, var.addr, var.size)
            if conflicts and "[size forced:" not in var.evidence:
                errors.append(
                    "ram %s %s size %s contradicts static access: %s"
                    % (hex6(var.addr), var.name, var.size_text,
                       "; ".join(conflicts[:4]))
                )
        for overlay in names.overlays.values():
            conflicts = profile_conflicts(profile, overlay.addr, overlay.size)
            if conflicts and "[size forced:" not in overlay.evidence:
                errors.append(
                    "%s %s size %s contradicts static access: %s"
                    % (overlay_owner(overlay), overlay.name, overlay.size_text,
                       "; ".join(conflicts[:4]))
                )

    return errors


def checked_size_evidence(args, addr, size, size_text, evidence):
    profile = load_profile(args.profile)
    conflicts = profile_conflicts(profile, addr, size)
    if not conflicts:
        return evidence
    if not args.force_size:
        raise NamesError(
            "size %s contradicts the static accesses (%s); pass "
            "--force-size REASON if the declaration is still right"
            % (size_text, "; ".join(conflicts[:4]))
        )
    reason = args.force_size.strip()
    if not reason:
        raise NamesError("--force-size needs a reason")
    print("warning: size %s forced at %s: %s"
          % (size_text, hex6(addr), "; ".join(conflicts[:4])),
          file=sys.stderr)
    return evidence + " [size forced: %s]" % " ".join(reason.split())


def cmd_add_var(args):
    addr = parse_address(args.address, "ram")
    if addr < RAM_START or addr > RAM_END:
        raise NamesError("ram address %s is outside the work RAM" % hex6(addr))
    size, size_text = parse_size(args.size)
    validate_name(args.name, "ram")
    evidence = validate_evidence(args.evidence, "ram")
    if addr + size > ADDRESS_SPACE:
        raise NamesError("variable %s runs past the address space" % hex6(addr))
    with Lock(args.lock):
        names = read_names(args.db, strict=False)
        before = collision_errors(names) + alias_errors(names)
        for var in names.vars.values():
            if var.name == args.name:
                raise NamesError("ram name '%s' is already used at %s"
                                 % (args.name, hex6(var.addr)))
            if addr < var.addr + var.size and var.addr < addr + size:
                raise NamesError("%s overlaps %s (%s)"
                                 % (hex6(addr), hex6(var.addr), var.name))
        for func in names.funcs.values():
            if func.name == args.name:
                raise NamesError("function name '%s' is already used" % args.name)
        for name in names.structs:
            if name == args.name:
                raise NamesError("struct name '%s' is already used" % args.name)
        evidence = checked_size_evidence(args, addr, size, size_text, evidence)
        names.vars[addr] = RamVar(addr, size, size_text, args.name, evidence)
        refuse_collisions(names, before)
        save_names(args.db, names)
    print("added ram %s %s %s" % (hex6(addr), size_text, args.name))
    return 0


def cmd_add_overlay(args):
    overlay = parse_overlay_declaration(args.group, args.address, args.size,
                                        args.name, args.evidence)
    with Lock(args.lock):
        names = read_names(args.db, strict=False)
        before = collision_errors(names) + alias_errors(names)
        taken = [kind for kind, _item in find_named(names, overlay.name)
                 if kind != "field"]
        if taken:
            raise NamesError("name '%s' is already used by a %s"
                             % (overlay.name, taken[0]))
        for other in names.overlays.values():
            if other.group != overlay.group:
                continue
            if ranges_overlap(overlay.addr, overlay.size, other):
                raise NamesError("%s overlaps %s (%s) in group %s"
                                 % (hex6(overlay.addr), hex6(other.addr),
                                    other.name, other.group))
        overlay.evidence = checked_size_evidence(
            args, overlay.addr, overlay.size, overlay.size_text,
            overlay.evidence)
        names.overlays[overlay.key()] = overlay
        refuse_collisions(names, before)
        save_names(args.db, names)
    print("added overlay %s %s %s %s" % (overlay.group, hex6(overlay.addr),
                                         overlay.size_text, overlay.name))
    return 0


def cmd_add_func(args):
    addr = parse_address(args.address, "function")
    validate_name(args.name, "function")
    evidence = validate_evidence(args.evidence, "function")
    if addr % 2:
        raise NamesError("function address %s is odd" % hex6(addr))
    entries = load_analysis_entries(args)
    if addr not in entries:
        raise NamesError(
            "%s is not a function entry of the analysis (run ./dev analyze "
            "after adding entries)" % hex6(addr)
        )
    with Lock(args.lock):
        names = read_names(args.db, strict=False)
        before = collision_errors(names) + alias_errors(names)
        for func in names.funcs.values():
            if func.name == args.name:
                raise NamesError("function name '%s' is already used at %s"
                                 % (args.name, hex6(func.addr)))
            if func.addr == addr:
                raise NamesError("%s is already named %s"
                                 % (hex6(addr), func.name))
        for var in names.vars.values():
            if var.name == args.name:
                raise NamesError("ram name '%s' is already used" % args.name)
        for name in names.structs:
            if name == args.name:
                raise NamesError("struct name '%s' is already used" % args.name)
        names.funcs[addr] = FuncName(addr, args.name, evidence)
        refuse_collisions(names, before)
        save_names(args.db, names)
    print("added function %s %s" % (hex6(addr), args.name))
    return 0


def cmd_add_struct(args):
    validate_name(args.name, "struct")
    with Lock(args.lock):
        names = read_names(args.db, strict=False)
        before = collision_errors(names) + alias_errors(names)
        if args.name in names.structs:
            raise NamesError("struct '%s' already exists" % args.name)
        for var in names.vars.values():
            if var.name == args.name:
                raise NamesError("ram name '%s' is already used" % args.name)
        for func in names.funcs.values():
            if func.name == args.name:
                raise NamesError("function name '%s' is already used" % args.name)
        names.structs[args.name] = args.name
        refuse_collisions(names, before)
        save_names(args.db, names)
    print("added struct %s" % args.name)
    return 0


def cmd_add_field(args):
    validate_name(args.struct, "struct")
    validate_name(args.name, "field")
    offset = parse_offset(args.offset)
    size, size_text = parse_size(args.size)
    evidence = validate_evidence(args.evidence, "field")
    with Lock(args.lock):
        names = read_names(args.db, strict=False)
        before = collision_errors(names) + alias_errors(names)
        if args.struct not in names.structs:
            raise NamesError("no struct '%s'; add it first" % args.struct)
        for var in names.vars.values():
            if var.name == args.name:
                raise NamesError("ram name '%s' is already used" % args.name)
        for func in names.funcs.values():
            if func.name == args.name:
                raise NamesError("function name '%s' is already used" % args.name)
        if args.name in names.structs:
            raise NamesError("struct name '%s' is already used" % args.name)
        for field in names.fields.values():
            if field.struct != args.struct:
                continue
            if field.name == args.name:
                raise NamesError("struct %s already has field '%s'"
                                 % (args.struct, args.name))
            if offset < field.offset + field.size and field.offset < offset + size:
                raise NamesError("%s.%s at 0x%X overlaps %s.%s at 0x%X"
                                 % (args.struct, args.name, offset,
                                    args.struct, field.name, field.offset))
        names.fields[(args.struct, args.name)] = Field(
            args.struct, offset, size, size_text, args.name, evidence
        )
        refuse_collisions(names, before)
        save_names(args.db, names)
    print("added field %s 0x%02X %s %s"
          % (args.struct, offset, size_text, args.name))
    return 0


def find_named(names, text):
    matches = []
    if text in names.structs:
        matches.append(("struct", names.structs[text]))
    for var in names.vars.values():
        if var.name == text:
            matches.append(("ram", var))
    for overlay in names.overlays.values():
        if overlay.name == text:
            matches.append(("overlay", overlay))
    for func in names.funcs.values():
        if func.name == text:
            matches.append(("function", func))
    for field in names.fields.values():
        if field.name == text:
            matches.append(("field", field))
    for rom in names.roms.values():
        if rom.name == text:
            matches.append(("rom", rom))
    if text in names.aliases:
        matches.append(("alias", names.aliases[text]))
    return matches


def refuse_collisions(names, before):
    known = set(before)
    fresh = [error for error in collision_errors(names) + alias_errors(names)
             if error not in known]
    if fresh:
        raise NamesError("\n".join(fresh))


def cmd_add_rom(args):
    addr = parse_address(args.address, "rom")
    size, count, size_text = parse_rom_size(args.size)
    validate_name(args.name, "rom")
    validate_rom_vocabulary(args.kind, args.name)
    evidence = validate_evidence(args.evidence, "rom")
    if addr > ROM_END or (size is not None and addr + size > ROM_END + 1):
        raise NamesError("rom symbol %s is outside the cartridge space"
                         % hex6(addr))
    analysis = load_analysis_data(args.analysis)
    if analysis is None:
        raise NamesError("add-rom checks the symbol against %s, which is "
                         "missing; run ./dev translate" % args.analysis)
    entries = {int(value) for value in analysis.get("entries", ())}
    with Lock(args.lock):
        names = read_names(args.db, strict=False)
        if addr in names.roms:
            raise NamesError("%s is already named %s"
                             % (hex6(addr), names.roms[addr].name))
        before_collisions = collision_errors(names) + alias_errors(names)
        before_rom = rom_errors(names, entries, analysis) if names.roms else []
        names.roms[addr] = RomSym(addr, args.kind, size, count, size_text,
                                  args.name, evidence)
        if find_named(names, args.name)[1:]:
            raise NamesError("name '%s' is already used" % args.name)
        refuse_collisions(names, before_collisions)
        fresh = [error for error in rom_errors(names, entries, analysis)
                 if error not in before_rom]
        if fresh:
            raise NamesError("\n".join(fresh))
        save_names(args.db, names)
    print("added rom %s %s %s %s" % (hex6(addr), args.kind, size_text, args.name))
    return 0


def cmd_add_alias(args):
    if not NAME_RE.match(args.old):
        raise NamesError("invalid alias name '%s'" % args.old)
    evidence = validate_evidence(args.evidence, "alias")
    with Lock(args.lock):
        names = read_names(args.db, strict=False)
        if args.old in names.aliases:
            raise NamesError("alias '%s' already exists" % args.old)
        if find_named(names, args.old):
            raise NamesError("'%s' is a live name, not a retired one" % args.old)
        before = collision_errors(names) + alias_errors(names)
        names.aliases[args.old] = Alias(args.old, args.new, evidence)
        refuse_collisions(names, before)
        save_names(args.db, names)
    print("added alias %s -> %s" % (args.old, args.new))
    return 0


def cmd_rename(args):
    validate_name(args.new, "name")
    evidence = (validate_evidence(args.evidence, "rename")
                if args.evidence is not None else None)
    with Lock(args.lock):
        names = read_names(args.db, strict=False)
        matches = [match for match in find_named(names, args.old)
                   if match[0] != "alias"]
        if not matches:
            raise NamesError("no entry named '%s'" % args.old)
        if len(matches) > 1:
            raise NamesError("'%s' is ambiguous: %s" % (
                args.old, ", ".join(kind for kind, _ in matches)
            ))
        kind, item = matches[0]
        if args.keep_alias and kind not in ("ram", "overlay", "function", "rom",
                                            "field"):
            raise NamesError("--keep-alias works for variables, overlays, "
                             "functions, ROM symbols and fields, not a %s"
                             % kind)
        if evidence is not None and kind == "struct":
            raise NamesError("a struct has no evidence; rename its fields")
        if kind == "rom":
            validate_rom_vocabulary(item.kind, args.new)
        clash = [match for match in find_named(names, args.new)
                 if match[0] != "field" or kind == "field"]
        if kind == "field":
            clash = [match for match in clash if match[0] != "field"
                     or match[1].struct == item.struct]
        if clash or args.new in names.aliases:
            raise NamesError("name '%s' is already used" % args.new)
        before = collision_errors(names) + alias_errors(names)
        retarget = {}
        if kind == "struct":
            old = item
            retarget = {field_identifier(field):
                        "%s_%s" % (args.new, field.name)
                        for field in names.fields.values() if field.struct == old}
            names.structs.pop(old)
            names.structs[args.new] = args.new
            for key in [key for key in names.fields if key[0] == old]:
                field = names.fields.pop(key)
                field.struct = args.new
                names.fields[(args.new, field.name)] = field
        elif kind == "field":
            retarget = {field_identifier(item): field_identifier(item, args.new)}
            names.fields.pop((item.struct, item.name))
            item.name = args.new
            names.fields[(item.struct, args.new)] = item
        else:
            retarget = {args.old: args.new}
            item.name = args.new
        if evidence is not None:
            item.evidence = evidence
        for alias in names.aliases.values():
            alias.new = retarget.get(alias.new, alias.new)
        if args.keep_alias:
            old_identifier, new_identifier = next(iter(retarget.items()))
            if kind == "field":
                why = ("deprecated: field %s 0x%02X was renamed to %s: %s"
                       % (item.struct, item.offset, new_identifier,
                          item.evidence))
            elif kind == "overlay":
                why = ("deprecated: overlay %s %s was renamed to %s"
                       % (item.group, hex6(item.addr), new_identifier))
            else:
                why = ("deprecated: %s %s was renamed to %s"
                       % (kind, hex6(item.addr), new_identifier))
            names.aliases[old_identifier] = Alias(old_identifier,
                                                  new_identifier, why)
        refuse_collisions(names, before)
        save_names(args.db, names)
    print("renamed %s %s%s" % (kind, args.new,
                               " (alias %s kept)" % next(iter(retarget))
                               if args.keep_alias else ""))
    return 0


def cmd_remove(args):
    with Lock(args.lock):
        names = read_names(args.db, strict=False)
        target = args.target
        removed = None
        if ADDR_RE.match(target):
            addr = parse_address(target, "remove")
            if addr in names.vars:
                removed = "ram %s %s" % (hex6(addr), names.vars[addr].name)
                names.vars.pop(addr)
            elif addr in names.funcs:
                removed = "function %s %s" % (hex6(addr), names.funcs[addr].name)
                names.funcs.pop(addr)
            elif addr in names.roms:
                removed = "rom %s %s" % (hex6(addr), names.roms[addr].name)
                names.roms.pop(addr)
            else:
                starting = sorted((overlay for overlay in names.overlays.values()
                                   if overlay.addr == addr), key=Overlay.key)
                if len(starting) > 1:
                    raise NamesError("%s starts overlays of several groups "
                                     "(%s); remove one by name" % (
                                         hex6(addr), ", ".join(
                                             overlay.name for overlay in starting)))
                if starting:
                    removed = "%s %s" % (overlay_owner(starting[0]),
                                         starting[0].name)
                    names.overlays.pop(starting[0].key())
        if removed is None:
            matches = find_named(names, target)
            if len(matches) > 1:
                raise NamesError("'%s' is ambiguous: %s" % (
                    target, ", ".join(kind for kind, _ in matches)
                ))
            if matches:
                kind, item = matches[0]
                if kind == "struct":
                    for key in [key for key in names.fields if key[0] == item]:
                        names.fields.pop(key)
                    names.structs.pop(item)
                    removed = "struct %s" % item
                elif kind == "field":
                    names.fields.pop((item.struct, item.name))
                    removed = "field %s.%s" % (item.struct, item.name)
                elif kind == "ram":
                    names.vars.pop(item.addr)
                    removed = "ram %s %s" % (hex6(item.addr), item.name)
                elif kind == "rom":
                    names.roms.pop(item.addr)
                    removed = "rom %s %s" % (hex6(item.addr), item.name)
                elif kind == "overlay":
                    names.overlays.pop(item.key())
                    removed = "%s %s" % (overlay_owner(item), item.name)
                elif kind == "alias":
                    names.aliases.pop(item.old)
                    removed = "alias %s" % item.old
                else:
                    names.funcs.pop(item.addr)
                    removed = "function %s %s" % (hex6(item.addr), item.name)
        if removed is None:
            raise NamesError("no entry named or at '%s'" % target)
        dangling = alias_errors(names)
        if dangling:
            raise NamesError("\n".join(dangling + [
                "remove or retarget those aliases first"]))
        save_names(args.db, names)
    print("removed %s" % removed)
    return 0


def static_summary(profile, addr):
    if profile is None:
        return None
    record = profile.get("ram", {}).get(hex6(addr))
    if record is None:
        return "static: no absolute access"
    return (
        "static: accesses=%d read=%d write=%d rmw=%d address=%d sizes=%s"
        % (
            record["accesses"], record["read"], record["write"],
            record["rmw"], record["address"],
            ",".join("%s:%s" % item for item in record["sizes"].items()),
        )
    )


def cmd_show(args):
    names = read_names(args.db, strict=False)
    profile = load_profile(args.profile) if args.profile and os.path.exists(args.profile) else None
    target = args.target
    if ADDR_RE.match(target):
        addr = parse_address(target, "show")
        covering = sorted((overlay for overlay in names.overlays.values()
                           if overlay.addr <= addr < overlay.addr + overlay.size),
                          key=Overlay.key)
        if addr in names.vars or covering:
            if addr in names.vars:
                var = names.vars[addr]
                print("ram %s size=%s %s"
                      % (hex6(var.addr), var.size_text, var.name))
                print("  evidence: %s" % var.evidence)
            for overlay in covering:
                print("overlay %s %s size=%s %s"
                      % (overlay.group, hex6(overlay.addr), overlay.size_text,
                         overlay.name))
                print("  evidence: %s" % overlay.evidence)
            summary = static_summary(profile, addr)
            if summary:
                print("  %s" % summary)
            return 0
        if addr in names.funcs:
            func = names.funcs[addr]
            print("function %s %s" % (hex6(func.addr), func.name))
            print("  evidence: %s" % func.evidence)
            uses = []
            if profile is not None:
                for address, record in profile.get("ram", {}).items():
                    for use in record.get("uses", ()):
                        if use[0] == hex6(addr):
                            uses.append((address, use[1], use[2], use[3]))
            if uses:
                print("  absolute ram uses: %d" % len(uses))
                for address, pc, kind, size in uses[:20]:
                    print("    %s %s %s %d" % (address, pc, kind, size))
            return 0
        if addr in names.roms:
            rom = names.roms[addr]
            print("rom %s %s size=%s %s"
                  % (hex6(rom.addr), rom.kind, rom.size_text, rom.name))
            print("  evidence: %s" % rom.evidence)
            return 0
    matches = find_named(names, target)
    if not matches:
        raise NamesError("no entry named '%s'" % target)
    if len(matches) > 1:
        raise NamesError("'%s' is ambiguous: %s" % (
            target, ", ".join(kind for kind, _ in matches)
        ))
    kind, item = matches[0]
    if kind in ("ram", "overlay"):
        return cmd_show(argparse.Namespace(db=args.db, profile=args.profile,
                                          target=hex6(item.addr)))
    if kind in ("function", "rom"):
        return cmd_show(argparse.Namespace(db=args.db, profile=args.profile,
                                          target=hex6(item.addr)))
    if kind == "alias":
        print("alias %s -> %s (deprecated)" % (item.old, item.new))
        print("  evidence: %s" % item.evidence)
        return 0
    if kind == "struct":
        print("struct %s size=0x%X fields=%d" % (
            item, struct_size(names, item),
            sum(1 for field in names.fields.values() if field.struct == item)
        ))
        for field in sorted((field for field in names.fields.values()
                             if field.struct == item),
                            key=lambda field: field.offset):
            print("  0x%02X %s %s  %s"
                  % (field.offset, field.size_text, field.name, field.evidence))
        return 0
    print("field %s.%s offset=0x%02X size=%s"
          % (item.struct, item.name, item.offset, item.size_text))
    print("  evidence: %s" % item.evidence)
    return 0


def struct_size(names, name):
    total = 0
    for field in names.fields.values():
        if field.struct == name:
            total = max(total, field.offset + field.size)
    return total


def cmd_list(args):
    names = read_names(args.db, strict=False)
    for var in sorted(names.vars.values(), key=lambda item: item.addr):
        print("ram %s %s %s" % (hex6(var.addr), var.size_text, var.name))
    for overlay in sorted(names.overlays.values(), key=Overlay.key):
        print("overlay %s %s %s %s" % (overlay.group, hex6(overlay.addr),
                                       overlay.size_text, overlay.name))
    for func in sorted(names.funcs.values(), key=lambda item: item.addr):
        print("func %s %s" % (hex6(func.addr), func.name))
    for name in sorted(names.structs):
        print("struct %s size=0x%X fields=%d" % (
            name, struct_size(names, name),
            sum(1 for field in names.fields.values() if field.struct == name)
        ))
    for rom in sorted(names.roms.values(), key=lambda item: item.addr):
        print("rom %s %s %s %s" % (hex6(rom.addr), rom.kind, rom.size_text,
                                   rom.name))
    for alias in sorted(names.aliases.values(), key=lambda item: item.old):
        print("alias %s %s" % (alias.old, alias.new))
    return 0


def cmd_check(args):
    try:
        names = read_names(args.db, strict=True)
    except NamesError as error:
        for line in str(error).splitlines():
            print("ERROR: %s" % line)
        print("FAIL: names-check invalid database")
        return 1
    entries = load_analysis_entries(args)
    profile = load_profile(args.profile)
    analysis = load_analysis_data(args.analysis)
    errors = check_names(names, entries, profile, analysis)
    for error in errors:
        print("ERROR: %s" % error)
    if errors:
        print("FAIL: names-check %d errors" % len(errors))
        return 1
    print("PASS: names-check %s" % stats_text(names))
    return 0


def stats_text(names):
    return ("vars=%d funcs=%d structs=%d fields=%d field_accessors=%d "
            "rom_symbols=%d aliases=%d overlays=%d"
            % (len(names.vars), len(names.funcs), len(names.structs),
               len(names.fields),
               sum(1 for field in names.fields.values()
                   if field_has_accessor(field)),
               len(names.roms), len(names.aliases), len(names.overlays)))


def cmd_stats(args):
    names = read_names(args.db, strict=False)
    print(stats_text(names))
    return 0


HEADER_ACCESS = {
    1: ("uint8_t", "rd8", "wr8"),
    2: ("uint16_t", "rd16", "wr16"),
    4: ("uint32_t", "rd32", "wr32"),
}


def variable_header_lines(var):
    lines = ["#define %s 0x%06Xu" % (var.name, var.addr),
             "#define %s_size %du" % (var.name, var.size)]
    if var.size in HEADER_ACCESS:
        ctype, reader, writer = HEADER_ACCESS[var.size]
        lines.append("static inline %s %s_read(void)" % (ctype, var.name))
        lines.append("{")
        lines.append("  return %s((uint32_t)%s);" % (reader, var.name))
        lines.append("}")
        lines.append("static inline void %s_write(%s value)"
                     % (var.name, ctype))
        lines.append("{")
        lines.append("  %s((uint32_t)%s, value);" % (writer, var.name))
        lines.append("}")
    lines.append("")
    return lines


def render_header(names):
    lines = [
        "/* generated by tools/names.py from db/names; do not edit */",
        "#ifndef RISTAR_NAMES_H",
        "#define RISTAR_NAMES_H",
        "",
        "#include <stdint.h>",
        "#include \"m68k.h\"",
        "#include \"bus.h\"",
        "",
    ]
    for var in sorted(names.vars.values(), key=lambda item: item.addr):
        lines.extend(variable_header_lines(var))
    for overlay in sorted(names.overlays.values(), key=Overlay.key):
        lines.extend(variable_header_lines(overlay))
    for func in sorted(names.funcs.values(), key=lambda item: item.addr):
        lines.append("void fn_%s(struct cpu *c);" % hex6(func.addr))
        lines.append("#define %s fn_%s" % (func.name, hex6(func.addr)))
        lines.append("#define %s_addr 0x%06Xu" % (func.name, func.addr))
        lines.append("")
    for name in sorted(names.structs):
        fields = sorted((field for field in names.fields.values()
                         if field.struct == name),
                        key=lambda field: field.offset)
        for field in fields:
            lines.append("#define %s_%s 0x%02X"
                         % (name, field.name, field.offset))
        lines.append("#define %s_size 0x%X" % (name, struct_size(names, name)))
        for field in fields:
            if not field_has_accessor(field):
                continue
            ctype, reader, writer = HEADER_ACCESS[field.size]
            macro = "%s_%s" % (name, field.name)
            lines.append("static inline %s %s_read(uint32_t base)"
                         % (ctype, macro))
            lines.append("{")
            lines.append("  return %s(base + (uint32_t)%s);" % (reader, macro))
            lines.append("}")
            lines.append("static inline void %s_write(uint32_t base, %s value)"
                         % (macro, ctype))
            lines.append("{")
            lines.append("  %s(base + (uint32_t)%s, value);" % (writer, macro))
            lines.append("}")
        lines.append("")
    for rom in sorted(names.roms.values(), key=lambda item: item.addr):
        lines.append("#define %s 0x%06Xu" % (rom.name, rom.addr))
        if rom.size is not None:
            lines.append("#define %s_size %du" % (rom.name, rom.size))
        if rom.count is not None:
            lines.append("#define %s_count %du" % (rom.name, rom.count))
        lines.append("")
    for alias in sorted(names.aliases.values(), key=lambda item: item.old):
        kind, item = entry_by_name(names, alias.new)
        lines.append("/* deprecated: %s is the old spelling of %s */"
                     % (alias.old, alias.new))
        for suffix in entry_suffixes(kind, item):
            lines.append("#define %s%s %s%s"
                         % (alias.old, suffix, alias.new, suffix))
        lines.append("")
    lines.append("#endif")
    return "\n".join(lines) + "\n"


def cmd_export_header(args):
    names = read_names(args.db, strict=True)
    errors = collision_errors(names) + alias_errors(names)
    if errors:
        raise NamesError("\n".join(errors))
    text = render_header(names)
    if getattr(args, "stdout", False):
        sys.stdout.write(text)
    else:
        changed = write_text(args.out, text)
        print("%s %s" % ("wrote" if changed else "unchanged", args.out))
    return 0


def add_common(parser):
    default_db = os.path.join(ROOT, "db", "names")
    parser.add_argument("--db", default=default_db, help="name database directory")
    parser.add_argument("--rom", default=os.path.join(ROOT, "rom", "ristar.md"))
    parser.add_argument(
        "--analysis-db", default=os.path.join(ROOT, "db"),
        help="analysis database directory used when --analysis is missing"
    )
    parser.add_argument(
        "--analysis", default=os.path.join(ROOT, "build", "gen", "analysis.json")
    )
    parser.add_argument(
        "--profile",
        default=os.path.join(ROOT, "build", "analysis", "ram_access.json"),
    )
    parser.add_argument("--segment", action="append", default=[])
    parser.add_argument(
        "--lock", default=os.path.join(ROOT, "build", "names.lock"),
        help="flock file used around modifications",
    )


def main(argv):
    parser = argparse.ArgumentParser(
        prog="names.py",
        description="RAM variable, function, struct and ROM symbol names"
    )
    subparsers = parser.add_subparsers(dest="command", required=True)

    var_parser = subparsers.add_parser("add-var")
    add_common(var_parser)
    var_parser.add_argument("address")
    var_parser.add_argument("size")
    var_parser.add_argument("name")
    var_parser.add_argument("--evidence", required=True)
    var_parser.add_argument("--force-size", metavar="REASON")

    overlay_parser = subparsers.add_parser("add-overlay")
    add_common(overlay_parser)
    overlay_parser.add_argument("group")
    overlay_parser.add_argument("address")
    overlay_parser.add_argument("size")
    overlay_parser.add_argument("name")
    overlay_parser.add_argument("--evidence", required=True)
    overlay_parser.add_argument("--force-size", metavar="REASON")

    func_parser = subparsers.add_parser("add-func")
    add_common(func_parser)
    func_parser.add_argument("address")
    func_parser.add_argument("name")
    func_parser.add_argument("--evidence", required=True)

    struct_parser = subparsers.add_parser("add-struct")
    add_common(struct_parser)
    struct_parser.add_argument("name")

    field_parser = subparsers.add_parser("add-field")
    add_common(field_parser)
    field_parser.add_argument("struct")
    field_parser.add_argument("offset")
    field_parser.add_argument("size")
    field_parser.add_argument("name")
    field_parser.add_argument("--evidence", required=True)

    rom_parser = subparsers.add_parser("add-rom")
    add_common(rom_parser)
    rom_parser.add_argument("address")
    rom_parser.add_argument("kind", help=", ".join(sorted(ROM_KIND_SUFFIXES)))
    rom_parser.add_argument("size", help="-, N bytes or COUNT*ENTRY_BYTES")
    rom_parser.add_argument("name")
    rom_parser.add_argument("--evidence", required=True)

    alias_parser = subparsers.add_parser("add-alias")
    add_common(alias_parser)
    alias_parser.add_argument("old")
    alias_parser.add_argument("new")
    alias_parser.add_argument("--evidence", required=True)

    rename_parser = subparsers.add_parser("rename")
    add_common(rename_parser)
    rename_parser.add_argument("old")
    rename_parser.add_argument("new")
    rename_parser.add_argument("--evidence",
                               help="replace the entry's evidence")
    rename_parser.add_argument("--keep-alias", action="store_true",
                               help="keep the old name as a deprecated alias")

    remove_parser = subparsers.add_parser("remove")
    add_common(remove_parser)
    remove_parser.add_argument("target")

    show_parser = subparsers.add_parser("show")
    add_common(show_parser)
    show_parser.add_argument("target")

    list_parser = subparsers.add_parser("list")
    add_common(list_parser)

    check_parser = subparsers.add_parser("check")
    add_common(check_parser)

    stats_parser = subparsers.add_parser("stats")
    add_common(stats_parser)

    export_parser = subparsers.add_parser("export-header")
    add_common(export_parser)
    export_parser.add_argument(
        "--out", default=os.path.join(ROOT, "build", "gen", "names.h")
    )
    export_parser.add_argument("--stdout", action="store_true")

    args = parser.parse_args(argv)
    try:
        if args.command == "add-var":
            return cmd_add_var(args)
        if args.command == "add-overlay":
            return cmd_add_overlay(args)
        if args.command == "add-func":
            return cmd_add_func(args)
        if args.command == "add-struct":
            return cmd_add_struct(args)
        if args.command == "add-field":
            return cmd_add_field(args)
        if args.command == "add-rom":
            return cmd_add_rom(args)
        if args.command == "add-alias":
            return cmd_add_alias(args)
        if args.command == "rename":
            return cmd_rename(args)
        if args.command == "remove":
            return cmd_remove(args)
        if args.command == "show":
            return cmd_show(args)
        if args.command == "list":
            return cmd_list(args)
        if args.command == "check":
            return cmd_check(args)
        if args.command == "stats":
            return cmd_stats(args)
        if args.command == "export-header":
            return cmd_export_header(args)
        raise NamesError("unknown command")
    except NamesError as error:
        for line in str(error).splitlines():
            print("ERROR: %s" % line, file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
