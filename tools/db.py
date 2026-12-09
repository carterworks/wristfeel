#!/usr/bin/env python3
"""Analysis database editor.

Committed facts about the game ROM live in three text files under db/.
Every write goes through this tool so ranges, sorting and names stay valid.
"""

import argparse
import json
import os
import re
import sys

ROM_END = 0x200000
RAM_START = 0xFF0000
RAM_END = 0xFFFFFF
KINDS = "jcv"
NAME_RE = re.compile(r"^[a-z][a-z0-9_]*$")
HEX_RE = re.compile(r"^(?:0[xX]|\$)?([0-9a-fA-F]+)$")
ENTRY_RE = re.compile(r"^([0-9A-F]{6}) (.+)$")
EDGE_RE = re.compile(r"^([jcv]) ([0-9A-F]{6}) ([0-9A-F]{6})$")
UPPER_ADDR_RE = re.compile(r"^[0-9A-F]{6}$")

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


class DbError(Exception):
    pass


def hex_addr(value):
    return "%06X" % value


def parse_addr(text, what):
    match = HEX_RE.match(text.strip())
    if not match:
        raise DbError("invalid %s address '%s'" % (what, text))
    return int(match.group(1), 16)


def validate_code_addr(value, what):
    if value % 2:
        raise DbError("%s address %s is odd" % (what, hex_addr(value)))
    if value >= ROM_END:
        raise DbError("%s address %s is outside the ROM" % (what, hex_addr(value)))


def validate_name(name, what):
    if not NAME_RE.match(name):
        raise DbError("invalid %s name '%s'" % (what, name))
    if name.startswith("f_") or name.startswith("l_"):
        raise DbError("%s name '%s' uses a reserved prefix" % (what, name))


def db_paths(db):
    return {
        "entries": os.path.join(db, "entries.txt"),
        "indirect": os.path.join(db, "indirect.txt"),
        "names": os.path.join(db, "names.json"),
    }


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
    if text is None:
        return []
    return text.splitlines()


def read_entries(path):
    lines = split_lines(read_text(path))
    entries = {}
    order = []
    origin = {}
    for number, line in enumerate(lines, 1):
        match = ENTRY_RE.match(line)
        if not match:
            raise DbError("%s:%d: invalid entry line" % (path, number))
        addr = int(match.group(1), 16)
        entries[addr] = match.group(2)
        order.append(addr)
        origin[addr] = number
    return entries, order, origin


def read_edges(path):
    lines = split_lines(read_text(path))
    edges = set()
    order = []
    origin = {}
    for number, line in enumerate(lines, 1):
        match = EDGE_RE.match(line)
        if not match:
            raise DbError("%s:%d: invalid edge line" % (path, number))
        edge = (match.group(1), int(match.group(2), 16), int(match.group(3), 16))
        edges.add(edge)
        order.append(edge)
        origin[edge] = number
    return edges, order, origin


def read_names(path):
    text = read_text(path)
    if text is None:
        return {"functions": {}, "ram": {}}
    try:
        loaded = json.loads(text)
    except json.JSONDecodeError as error:
        raise DbError("%s:%d: invalid JSON: %s" % (path, error.lineno, error.msg))
    if not isinstance(loaded, dict):
        raise DbError("%s:1: top level must be an object" % path)
    functions = loaded.get("functions", {})
    ram = loaded.get("ram", {})
    if not isinstance(functions, dict):
        raise DbError("%s:1: functions must be an object" % path)
    if not isinstance(ram, dict):
        raise DbError("%s:1: ram must be an object" % path)
    for addr, value in functions.items():
        if not isinstance(value, str):
            raise DbError("%s:1: function %s must be a string" % (path, addr))
    for addr, value in ram.items():
        if not isinstance(value, dict):
            raise DbError("%s:1: ram entry %s must be an object" % (path, addr))
        if not isinstance(value.get("name"), str):
            raise DbError("%s:1: ram entry %s needs a name" % (path, addr))
    return {"functions": dict(functions), "ram": dict(ram)}


def format_entries(entries):
    lines = []
    for addr in sorted(entries):
        lines.append("%s %s" % (hex_addr(addr), entries[addr]))
    return "".join(line + "\n" for line in lines)


def edge_key(edge):
    kind, source, target = edge
    return (source, target, kind)


def format_edges(edges):
    lines = []
    for kind, source, target in sorted(edges, key=edge_key):
        lines.append("%s %s %s" % (kind, hex_addr(source), hex_addr(target)))
    return "".join(line + "\n" for line in lines)


def format_names(names):
    return json.dumps(names, indent=2, sort_keys=True) + "\n"


def ensure_database_files(db):
    paths = db_paths(db)
    if not os.path.exists(paths["entries"]):
        write_text(paths["entries"], "")
    if not os.path.exists(paths["indirect"]):
        write_text(paths["indirect"], "")
    if not os.path.exists(paths["names"]):
        write_text(paths["names"], format_names({"functions": {}, "ram": {}}))


def bool_is_int(value):
    return isinstance(value, bool)


def load_for_modify_entries(paths):
    entries, order, origin = read_entries(paths["entries"])
    seen = set()
    for addr in order:
        if addr in seen:
            raise DbError("%s:%d: duplicate address %s" % (paths["entries"], origin[addr], hex_addr(addr)))
        seen.add(addr)
    return entries


def check_existing_edges(paths):
    edges, order, origin = read_edges(paths["indirect"])
    seen = set()
    for edge in order:
        if edge in seen:
            raise DbError("%s:%d: duplicate edge" % (paths["indirect"], origin[edge]))
        seen.add(edge)
        kind, source, target = edge
        if source > 0xFFFFFF:
            raise DbError("%s:%d: from address out of range" % (paths["indirect"], origin[edge]))
        if target % 2 or target >= ROM_END:
            raise DbError("%s:%d: invalid target address" % (paths["indirect"], origin[edge]))
    return edges


def check_existing_names(paths):
    names = read_names(paths["names"])
    function_names = {}
    for addr_text, name in names["functions"].items():
        if not UPPER_ADDR_RE.match(addr_text):
            raise DbError("%s: invalid function address %s" % (paths["names"], addr_text))
        addr = int(addr_text, 16)
        validate_code_addr(addr, "function")
        validate_name(name, "function")
        if name in function_names and function_names[name] != addr:
            raise DbError("%s: function name '%s' is already used" % (paths["names"], name))
        function_names[name] = addr
    ram_names = {}
    for addr_text, item in names["ram"].items():
        if not UPPER_ADDR_RE.match(addr_text):
            raise DbError("%s: invalid ram address %s" % (paths["names"], addr_text))
        addr = int(addr_text, 16)
        if addr < RAM_START or addr > RAM_END:
            raise DbError("%s: ram address %s is outside the work RAM" % (paths["names"], addr_text))
        name = item["name"]
        validate_name(name, "ram")
        if name in ram_names and ram_names[name] != addr:
            raise DbError("%s: ram name '%s' is already used" % (paths["names"], name))
        ram_names[name] = addr
    return names


def cmd_import_edges(db, sources):
    paths = db_paths(db)
    existing = check_existing_edges(paths)
    imported = set()
    skipped = []
    for source_path in sources:
        text = read_text(source_path)
        if text is None:
            raise DbError("%s: no such file" % source_path)
        for number, line in enumerate(split_lines(text), 1):
            if not line.strip():
                continue
            fields = line.split()
            if len(fields) != 3:
                raise DbError("%s:%d: invalid edge line" % (source_path, number))
            kind, source_text, target_text = fields
            kind = kind.lower()
            if kind not in KINDS:
                continue
            source = parse_addr(source_text, "from")
            target = parse_addr(target_text, "to")
            if source > 0xFFFFFF:
                raise DbError("%s:%d: from address out of range" % (source_path, number))
            if target % 2 or target >= ROM_END:
                skipped.append((kind, source, target))
                continue
            imported.add((kind, source, target))
    new_edges = imported - existing
    total = existing | imported
    if new_edges:
        write_text(paths["indirect"], format_edges(total))
    ensure_database_files(db)
    for kind, source, target in skipped:
        print("skipped %s %s %s" % (kind, hex_addr(source), hex_addr(target)))
    print("imported %d new, %d total" % (len(new_edges), len(total)))
    return 0


def cmd_add_edge(db, kind, source_text, target_text):
    paths = db_paths(db)
    kind = kind.lower()
    if kind not in KINDS:
        raise DbError("invalid edge kind '%s'" % kind)
    source = parse_addr(source_text, "from")
    target = parse_addr(target_text, "to")
    if source > 0xFFFFFF:
        raise DbError("from address %s is outside the address space" % hex_addr(source))
    if target % 2:
        raise DbError("to address %s is odd" % hex_addr(target))
    if target >= ROM_END:
        raise DbError("to address %s is outside the ROM" % hex_addr(target))
    edges = check_existing_edges(paths)
    edge = (kind, source, target)
    edges.add(edge)
    write_text(paths["indirect"], format_edges(edges))
    ensure_database_files(db)
    print("added edge %s %s %s" % (kind, hex_addr(source), hex_addr(target)))
    return 0


def cmd_add_entry(db, addr_text, note_words):
    paths = db_paths(db)
    addr = parse_addr(addr_text, "entry")
    validate_code_addr(addr, "entry")
    note = " ".join(note_words).strip()
    if not note:
        raise DbError("entry note must not be empty")
    entries = load_for_modify_entries(paths)
    entries[addr] = note
    write_text(paths["entries"], format_entries(entries))
    ensure_database_files(db)
    print("added entry %s" % hex_addr(addr))
    return 0


def cmd_name_function(db, addr_text, name):
    paths = db_paths(db)
    addr = parse_addr(addr_text, "function")
    validate_code_addr(addr, "function")
    validate_name(name, "function")
    names = check_existing_names(paths)
    for addr_key, existing_name in names["functions"].items():
        if existing_name == name and int(addr_key, 16) != addr:
            raise DbError("function name '%s' is already used at %s" % (name, addr_key))
    names["functions"][hex_addr(addr)] = name
    write_text(paths["names"], format_names(names))
    ensure_database_files(db)
    print("named function %s %s" % (hex_addr(addr), name))
    return 0


def cmd_name_ram(db, addr_text, size_text, name, note_words):
    paths = db_paths(db)
    addr = parse_addr(addr_text, "ram")
    if addr < RAM_START or addr > RAM_END:
        raise DbError("ram address %s is outside the work RAM" % hex_addr(addr))
    try:
        size = int(size_text, 0)
    except ValueError:
        raise DbError("invalid ram size '%s'" % size_text)
    if size <= 0:
        raise DbError("ram size must be positive")
    validate_name(name, "ram")
    names = check_existing_names(paths)
    for addr_key, item in names["ram"].items():
        if item["name"] == name and int(addr_key, 16) != addr:
            raise DbError("ram name '%s' is already used at %s" % (name, addr_key))
    names["ram"][hex_addr(addr)] = {
        "name": name,
        "size": size,
        "note": " ".join(note_words),
    }
    write_text(paths["names"], format_names(names))
    ensure_database_files(db)
    print("named ram %s %s" % (hex_addr(addr), name))
    return 0


def check_entries_file(path, errors):
    text = read_text(path)
    lines = split_lines(text)
    seen = set()
    previous = None
    for number, line in enumerate(lines, 1):
        if not line:
            errors.append((path, number, "blank line"))
            continue
        match = ENTRY_RE.match(line)
        if not match:
            errors.append((path, number, "invalid entry line"))
            continue
        addr = int(match.group(1), 16)
        note = match.group(2)
        if not note.strip():
            errors.append((path, number, "empty note"))
        if addr % 2:
            errors.append((path, number, "odd address %s" % hex_addr(addr)))
        if addr >= ROM_END:
            errors.append((path, number, "address %s outside the ROM" % hex_addr(addr)))
        if addr in seen:
            errors.append((path, number, "duplicate address %s" % hex_addr(addr)))
        seen.add(addr)
        if previous is not None and addr < previous:
            errors.append((path, number, "addresses not sorted"))
        previous = addr
    return len(lines)


def check_edges_file(path, errors):
    text = read_text(path)
    lines = split_lines(text)
    seen = set()
    previous = None
    for number, line in enumerate(lines, 1):
        if not line:
            errors.append((path, number, "blank line"))
            continue
        match = EDGE_RE.match(line)
        if not match:
            errors.append((path, number, "invalid edge line"))
            continue
        kind = match.group(1)
        source = int(match.group(2), 16)
        target = int(match.group(3), 16)
        edge = (kind, source, target)
        if target % 2:
            errors.append((path, number, "odd target %s" % hex_addr(target)))
        if target >= ROM_END:
            errors.append((path, number, "target %s outside the ROM" % hex_addr(target)))
        if edge in seen:
            errors.append((path, number, "duplicate edge"))
        seen.add(edge)
        if previous is not None and edge_key(edge) < edge_key(previous):
            errors.append((path, number, "edges not sorted"))
        previous = edge
    return len(lines)


def collect_key_lines(text):
    lines_by_key = {}
    for number, line in enumerate(text.splitlines(), 1):
        match = re.match(r'\s*"([^"]+)"\s*:', line)
        if match:
            lines_by_key.setdefault(match.group(1), []).append(number)
    return lines_by_key


class OrderedPairs(list):
    pass


def ordered_hook(pairs):
    return OrderedPairs(pairs)


def pairs_dict(pairs):
    result = {}
    for key, value in pairs:
        result[key] = value
    return result


def check_names_file(path, errors):
    text = read_text(path)
    if text is None:
        return 0, 0
    try:
        document = json.loads(text, object_pairs_hook=ordered_hook)
    except json.JSONDecodeError as error:
        errors.append((path, error.lineno, "invalid JSON: %s" % error.msg))
        return 0, 0
    key_lines = collect_key_lines(text)

    def line_for(key):
        found = key_lines.get(key)
        return found[0] if found else 1

    if not isinstance(document, OrderedPairs):
        errors.append((path, 1, "top level must be an object"))
        return 0, 0

    top = {}
    for key, value in document:
        if key in top:
            errors.append((path, line_for(key), "duplicate key '%s'" % key))
        top[key] = value
    for key in top:
        if key not in ("functions", "ram"):
            errors.append((path, line_for(key), "unknown key '%s'" % key))
    for required in ("functions", "ram"):
        if required not in top:
            errors.append((path, 1, "missing key '%s'" % required))

    functions = top.get("functions", OrderedPairs())
    ram = top.get("ram", OrderedPairs())
    function_count = len(functions) if isinstance(functions, OrderedPairs) else 0
    ram_count = len(ram) if isinstance(ram, OrderedPairs) else 0

    if not isinstance(functions, OrderedPairs):
        errors.append((path, line_for("functions"), "functions must be an object"))
        functions = OrderedPairs()
    if not isinstance(ram, OrderedPairs):
        errors.append((path, line_for("ram"), "ram must be an object"))
        ram = OrderedPairs()

    def check_addr_key(addr_text, line):
        if not isinstance(addr_text, str) or not UPPER_ADDR_RE.match(addr_text):
            errors.append((path, line, "invalid address key '%s'" % addr_text))
            return None
        return int(addr_text, 16)

    function_owner = {}
    seen_functions = set()
    function_keys = []
    for addr_text, name in functions:
        line = line_for(addr_text)
        if addr_text in seen_functions:
            errors.append((path, line, "duplicate address %s" % addr_text))
        seen_functions.add(addr_text)
        function_keys.append(addr_text)
        addr = check_addr_key(addr_text, line)
        if addr is not None:
            if addr % 2:
                errors.append((path, line, "odd address %s" % addr_text))
            if addr >= ROM_END:
                errors.append((path, line, "address %s outside the ROM" % addr_text))
        if not isinstance(name, str):
            errors.append((path, line, "name must be a string"))
            continue
        try:
            validate_name(name, "function")
        except DbError as error:
            errors.append((path, line, str(error)))
            continue
        if name in function_owner and function_owner[name] != addr_text:
            errors.append((path, line, "name '%s' is already used at %s" % (name, function_owner[name])))
        function_owner[name] = addr_text
    for previous, current in zip(function_keys, function_keys[1:]):
        if current < previous:
            errors.append((path, line_for(current), "functions not sorted"))
            break

    ram_owner = {}
    seen_ram = set()
    ram_keys = []
    for addr_text, item in ram:
        line = line_for(addr_text)
        if addr_text in seen_ram:
            errors.append((path, line, "duplicate address %s" % addr_text))
        seen_ram.add(addr_text)
        ram_keys.append(addr_text)
        addr = check_addr_key(addr_text, line)
        if addr is not None and (addr < RAM_START or addr > RAM_END):
            errors.append((path, line, "ram address %s outside the work RAM" % addr_text))
        if not isinstance(item, OrderedPairs):
            errors.append((path, line, "ram entry must be an object"))
            continue
        fields = {}
        for field, value in item:
            if field in fields:
                errors.append((path, line, "duplicate field '%s'" % field))
            fields[field] = value
        for field in fields:
            if field not in ("name", "size", "note"):
                errors.append((path, line, "unknown field '%s'" % field))
        if "name" not in fields:
            errors.append((path, line, "missing name"))
            continue
        name = fields["name"]
        if not isinstance(name, str):
            errors.append((path, line, "name must be a string"))
            continue
        try:
            validate_name(name, "ram")
        except DbError as error:
            errors.append((path, line, str(error)))
            continue
        if name in ram_owner and ram_owner[name] != addr_text:
            errors.append((path, line, "name '%s' is already used at %s" % (name, ram_owner[name])))
        ram_owner[name] = addr_text
        size = fields.get("size")
        if "size" not in fields:
            errors.append((path, line, "missing size"))
        elif bool_is_int(size) or not isinstance(size, int):
            errors.append((path, line, "size must be an integer"))
        elif size <= 0:
            errors.append((path, line, "size must be positive"))
        if "note" in fields and not isinstance(fields["note"], str):
            errors.append((path, line, "note must be a string"))
    for previous, current in zip(ram_keys, ram_keys[1:]):
        if current < previous:
            errors.append((path, line_for(current), "ram entries not sorted"))
            break

    return function_count, ram_count


def cmd_check(db):
    paths = db_paths(db)
    errors = []
    entry_count = check_entries_file(paths["entries"], errors)
    edge_count = check_edges_file(paths["indirect"], errors)
    function_count, ram_count = check_names_file(paths["names"], errors)
    for path, line, problem in errors:
        print("ERROR: %s:%d: %s" % (path, line, problem))
    if errors:
        print("FAIL: db-check %d errors" % len(errors))
        return 1
    print(
        "PASS: db-check entries=%d edges=%d functions=%d ram=%d"
        % (entry_count, edge_count, function_count, ram_count)
    )
    return 0


def load_stats(db):
    paths = db_paths(db)
    entries, _, _ = read_entries(paths["entries"])
    edges, _, _ = read_edges(paths["indirect"])
    names = read_names(paths["names"])
    return entries, edges, names


def cmd_stats(db):
    entries, edges, names = load_stats(db)
    print("entries=%d" % len(entries))
    print("edges=%d" % len(edges))
    print("functions=%d" % len(names["functions"]))
    print("ram=%d" % len(names["ram"]))
    for kind in KINDS:
        selected = [edge for edge in edges if edge[0] == kind]
        targets = {edge[2] for edge in selected}
        print("%s edges=%d distinct_to=%d" % (kind, len(selected), len(targets)))
    return 0


def main(argv):
    parser = argparse.ArgumentParser(prog="db.py", description="edit the analysis database")
    parser.add_argument("--db", default=os.path.join(ROOT, "db"), help="database directory")
    subparsers = parser.add_subparsers(dest="command", required=True)

    import_parser = subparsers.add_parser("import-edges")
    import_parser.add_argument("files", nargs="+")

    edge_parser = subparsers.add_parser("add-edge")
    edge_parser.add_argument("kind")
    edge_parser.add_argument("from_addr")
    edge_parser.add_argument("to_addr")

    entry_parser = subparsers.add_parser("add-entry")
    entry_parser.add_argument("address")
    entry_parser.add_argument("note", nargs="+")

    function_parser = subparsers.add_parser("name-function")
    function_parser.add_argument("address")
    function_parser.add_argument("name")

    ram_parser = subparsers.add_parser("name-ram")
    ram_parser.add_argument("address")
    ram_parser.add_argument("size")
    ram_parser.add_argument("name")
    ram_parser.add_argument("note", nargs="*")

    subparsers.add_parser("check")
    subparsers.add_parser("stats")

    args = parser.parse_args(argv)
    try:
        if args.command == "import-edges":
            return cmd_import_edges(args.db, args.files)
        if args.command == "add-edge":
            return cmd_add_edge(args.db, args.kind, args.from_addr, args.to_addr)
        if args.command == "add-entry":
            return cmd_add_entry(args.db, args.address, args.note)
        if args.command == "name-function":
            return cmd_name_function(args.db, args.address, args.name)
        if args.command == "name-ram":
            return cmd_name_ram(args.db, args.address, args.size, args.name, args.note)
        if args.command == "check":
            return cmd_check(args.db)
        if args.command == "stats":
            return cmd_stats(args.db)
        raise DbError("unknown command")
    except DbError as error:
        print("ERROR: %s" % error, file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
