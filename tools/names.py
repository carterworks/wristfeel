#!/usr/bin/env python3
"""Name database for RAM variables, functions, structures and struct fields.

The database is three line-oriented files under db/names/.  Every write goes
through this tool so names, addresses, overlap rules and sorting stay valid;
parallel naming workers are serialised by an flock under build/.

    python3 tools/names.py add-var FFE5BC 1 decoder_save_flag \
        --evidence "004284 tests it and 00430A sets it to 1"
    python3 tools/names.py check
    python3 tools/names.py export-header --out build/gen/names.h
"""

import argparse
import fcntl
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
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
    directory = os.path.dirname(path)
    if directory:
        os.makedirs(directory, exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(text)
    os.replace(tmp, path)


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


class Names:
    def __init__(self):
        self.vars = {}
        self.funcs = {}
        self.structs = {}
        self.fields = {}

    def copy(self):
        result = Names()
        result.vars = dict(self.vars)
        result.funcs = dict(self.funcs)
        result.structs = dict(self.structs)
        result.fields = dict(self.fields)
        return result


def paths(db):
    return {
        "ram": os.path.join(db, "ram.txt"),
        "functions": os.path.join(db, "functions.txt"),
        "structs": os.path.join(db, "structs.txt"),
    }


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

    if errors:
        raise NamesError("\n".join(str(error) for error in errors))
    return names


def format_names(names):
    ram_lines = ["%s %s %s %s\n" % (
        hex6(var.addr), var.size_text, var.name, var.evidence
    ) for var in sorted(names.vars.values(), key=lambda item: item.addr)]
    func_lines = ["%s %s %s\n" % (
        hex6(func.addr), func.name, func.evidence
    ) for func in sorted(names.funcs.values(), key=lambda item: item.addr)]
    struct_lines = ["struct %s\n" % name for name in sorted(names.structs)]
    field_lines = ["field %s 0x%02X %s %s %s\n" % (
        field.struct, field.offset, field.size_text, field.name, field.evidence
    ) for field in sorted(
        names.fields.values(), key=lambda item: (item.struct, item.offset)
    )]
    return ram_lines, func_lines, struct_lines + field_lines


def save_names(db, names):
    ram_text, func_text, struct_text = format_names(names)
    write_text(paths(db)["ram"], "".join(ram_text))
    write_text(paths(db)["functions"], "".join(func_text))
    write_text(paths(db)["structs"], "".join(struct_text))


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


def check_names(names, entries, profile):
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

    macro_owner = {}

    def macro(name, owner):
        other = macro_owner.get(name)
        if other is not None and other != owner:
            errors.append("exported macro '%s' collides between %s and %s"
                          % (name, other, owner))
        macro_owner[name] = owner

    for var in names.vars.values():
        owner = "ram %s" % hex6(var.addr)
        macro(var.name, owner)
        macro("%s_size" % var.name, owner)
        if var.size in (1, 2, 4):
            macro("%s_read" % var.name, owner)
            macro("%s_write" % var.name, owner)

    for func in names.funcs.values():
        owner = "function %s" % hex6(func.addr)
        macro(func.name, owner)
        macro("%s_addr" % func.name, owner)

    for field in names.fields.values():
        owner = "field %s.%s" % (field.struct, field.name)
        macro("%s_%s" % (field.struct, field.name), owner)

    for name in names.structs:
        macro("%s_size" % name, "struct %s" % name)

    if profile is not None:
        for var in names.vars.values():
            conflicts = profile_conflicts(profile, var.addr, var.size)
            if conflicts and "[size forced:" not in var.evidence:
                errors.append(
                    "ram %s %s size %s contradicts static access: %s"
                    % (hex6(var.addr), var.name, var.size_text,
                       "; ".join(conflicts[:4]))
                )

    return errors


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
        profile = load_profile(args.profile)
        conflicts = profile_conflicts(profile, addr, size)
        if conflicts:
            if not args.force_size:
                raise NamesError(
                    "size %s contradicts the static accesses (%s); pass "
                    "--force-size REASON if the declaration is still right"
                    % (size_text, "; ".join(conflicts[:4]))
                )
            reason = args.force_size.strip()
            if not reason:
                raise NamesError("--force-size needs a reason")
            evidence += " [size forced: %s]" % " ".join(reason.split())
            print("warning: size %s forced at %s: %s"
                  % (size_text, hex6(addr), "; ".join(conflicts[:4])),
                  file=sys.stderr)
        names.vars[addr] = RamVar(addr, size, size_text, args.name, evidence)
        save_names(args.db, names)
    print("added ram %s %s %s" % (hex6(addr), size_text, args.name))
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
        save_names(args.db, names)
    print("added function %s %s" % (hex6(addr), args.name))
    return 0


def cmd_add_struct(args):
    validate_name(args.name, "struct")
    with Lock(args.lock):
        names = read_names(args.db, strict=False)
        if args.name in names.structs:
            raise NamesError("struct '%s' already exists" % args.name)
        for var in names.vars.values():
            if var.name == args.name:
                raise NamesError("ram name '%s' is already used" % args.name)
        for func in names.funcs.values():
            if func.name == args.name:
                raise NamesError("function name '%s' is already used" % args.name)
        names.structs[args.name] = args.name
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
    for func in names.funcs.values():
        if func.name == text:
            matches.append(("function", func))
    for field in names.fields.values():
        if field.name == text:
            matches.append(("field", field))
    return matches


def cmd_rename(args):
    validate_name(args.new, "name")
    with Lock(args.lock):
        names = read_names(args.db, strict=False)
        matches = find_named(names, args.old)
        if not matches:
            raise NamesError("no entry named '%s'" % args.old)
        if len(matches) > 1:
            raise NamesError("'%s' is ambiguous: %s" % (
                args.old, ", ".join(kind for kind, _ in matches)
            ))
        kind, item = matches[0]
        for var in names.vars.values():
            if var.name == args.new and not (kind == "ram" and var is item):
                raise NamesError("name '%s' is already used" % args.new)
        for func in names.funcs.values():
            if func.name == args.new and not (kind == "function" and func is item):
                raise NamesError("name '%s' is already used" % args.new)
        if args.new in names.structs and not (kind == "struct" and item == args.new):
            raise NamesError("name '%s' is already used" % args.new)
        if kind == "struct":
            old = item
            names.structs.pop(old)
            names.structs[args.new] = args.new
            for key in [key for key in names.fields if key[0] == old]:
                field = names.fields.pop(key)
                field.struct = args.new
                names.fields[(args.new, field.name)] = field
        elif kind == "field":
            if args.new in {field.name for field in names.fields.values()
                            if field.struct == item.struct}:
                raise NamesError("struct %s already has field '%s'"
                                 % (item.struct, args.new))
            names.fields.pop((item.struct, item.name))
            item.name = args.new
            names.fields[(item.struct, args.new)] = item
        else:
            item.name = args.new
        save_names(args.db, names)
    print("renamed %s %s" % (kind, args.new))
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
                else:
                    names.funcs.pop(item.addr)
                    removed = "function %s %s" % (hex6(item.addr), item.name)
        if removed is None:
            raise NamesError("no entry named or at '%s'" % target)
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
        if addr in names.vars:
            var = names.vars[addr]
            print("ram %s size=%s %s" % (hex6(var.addr), var.size_text, var.name))
            print("  evidence: %s" % var.evidence)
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
    matches = find_named(names, target)
    if not matches:
        raise NamesError("no entry named '%s'" % target)
    if len(matches) > 1:
        raise NamesError("'%s' is ambiguous: %s" % (
            target, ", ".join(kind for kind, _ in matches)
        ))
    kind, item = matches[0]
    if kind == "ram":
        return cmd_show(argparse.Namespace(db=args.db, profile=args.profile,
                                          target=hex6(item.addr)))
    if kind == "function":
        return cmd_show(argparse.Namespace(db=args.db, profile=args.profile,
                                          target=hex6(item.addr)))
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
    for func in sorted(names.funcs.values(), key=lambda item: item.addr):
        print("func %s %s" % (hex6(func.addr), func.name))
    for name in sorted(names.structs):
        print("struct %s size=0x%X fields=%d" % (
            name, struct_size(names, name),
            sum(1 for field in names.fields.values() if field.struct == name)
        ))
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
    errors = check_names(names, entries, profile)
    for error in errors:
        print("ERROR: %s" % error)
    if errors:
        print("FAIL: names-check %d errors" % len(errors))
        return 1
    print("PASS: names-check vars=%d funcs=%d structs=%d fields=%d"
          % (len(names.vars), len(names.funcs), len(names.structs),
             len(names.fields)))
    return 0


def cmd_stats(args):
    names = read_names(args.db, strict=False)
    print("vars=%d funcs=%d structs=%d"
          % (len(names.vars), len(names.funcs), len(names.structs)))
    return 0


HEADER_ACCESS = {
    1: ("uint8_t", "rd8", "wr8"),
    2: ("uint16_t", "rd16", "wr16"),
    4: ("uint32_t", "rd32", "wr32"),
}


def cmd_export_header(args):
    names = read_names(args.db, strict=True)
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
        lines.append("#define %s 0x%06Xu" % (var.name, var.addr))
        lines.append("#define %s_size %du" % (var.name, var.size))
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
    for func in sorted(names.funcs.values(), key=lambda item: item.addr):
        lines.append("void fn_%s(struct cpu *c);" % hex6(func.addr))
        lines.append("#define %s fn_%s" % (func.name, hex6(func.addr)))
        lines.append("#define %s_addr 0x%06Xu" % (func.name, func.addr))
        lines.append("")
    for name in sorted(names.structs):
        for field in sorted((field for field in names.fields.values()
                             if field.struct == name),
                            key=lambda field: field.offset):
            lines.append("#define %s_%s 0x%02X"
                         % (name, field.name, field.offset))
        lines.append("#define %s_size 0x%X" % (name, struct_size(names, name)))
        lines.append("")
    lines.append("#endif")
    text = "\n".join(lines) + "\n"
    if args.stdout:
        sys.stdout.write(text)
    else:
        write_text(args.out, text)
        print("wrote %s" % args.out)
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
        prog="names.py", description="RAM variable, function and struct names"
    )
    subparsers = parser.add_subparsers(dest="command", required=True)

    var_parser = subparsers.add_parser("add-var")
    add_common(var_parser)
    var_parser.add_argument("address")
    var_parser.add_argument("size")
    var_parser.add_argument("name")
    var_parser.add_argument("--evidence", required=True)
    var_parser.add_argument("--force-size", metavar="REASON")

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

    rename_parser = subparsers.add_parser("rename")
    add_common(rename_parser)
    rename_parser.add_argument("old")
    rename_parser.add_argument("new")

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
        if args.command == "add-func":
            return cmd_add_func(args)
        if args.command == "add-struct":
            return cmd_add_struct(args)
        if args.command == "add-field":
            return cmd_add_field(args)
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
