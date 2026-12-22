#!/usr/bin/env python3
"""Read the dynamic-linking interface of a WebAssembly module: its imports, its
exports and its dylink.0 metadata, names and types only (never code or data).

Usage: wasm_abi.py MODULE.wasm   prints one line per import and export.
"""

import sys
from pathlib import Path

VALUE_TYPES = {0x7F: "i32", 0x7E: "i64", 0x7D: "f32", 0x7C: "f64", 0x7B: "v128",
               0x70: "funcref", 0x6F: "externref"}
EXTERNAL_KINDS = {0: "func", 1: "table", 2: "memory", 3: "global", 4: "tag"}
SECTION_TYPE, SECTION_IMPORT, SECTION_FUNCTION, SECTION_GLOBAL, SECTION_EXPORT = 1, 2, 3, 6, 7
OP_I32_CONST, OP_I64_CONST, OP_GLOBAL_GET, OP_END = 0x41, 0x42, 0x23, 0x0B
DYLINK_MEM_INFO, DYLINK_NEEDED, DYLINK_EXPORT_INFO, DYLINK_IMPORT_INFO = 1, 2, 3, 4
WASM_SYMBOL_BINDING_WEAK = 1


class Reader:
    def __init__(self, data, offset=0, end=None):
        self.data = data
        self.offset = offset
        self.end = len(data) if end is None else end

    def at_end(self):
        return self.offset >= self.end

    def byte(self):
        value = self.data[self.offset]
        self.offset += 1
        return value

    def uleb(self):
        result = shift = 0
        while True:
            value = self.byte()
            result |= (value & 0x7F) << shift
            shift += 7
            if not value & 0x80:
                return result

    def name(self):
        length = self.uleb()
        text = self.data[self.offset:self.offset + length].decode("utf-8")
        self.offset += length
        return text

    def skip_constant_expression(self):
        opcode = self.byte()
        if opcode in (OP_I32_CONST, OP_I64_CONST, OP_GLOBAL_GET):
            self.uleb()
        else:
            raise ValueError("unsupported constant expression opcode 0x%02x" % opcode)
        if self.byte() != OP_END:
            raise ValueError("constant expression longer than one instruction")

    def limits(self):
        flags = self.byte()
        minimum = self.uleb()
        maximum = self.uleb() if flags & 1 else None
        return minimum, maximum


def value_type(code):
    return VALUE_TYPES.get(code, "0x%02x" % code)


def read_types(reader):
    types = []
    for _ in range(reader.uleb()):
        form = reader.byte()
        if form != 0x60:
            raise ValueError("unsupported type form 0x%02x" % form)
        params = [value_type(reader.byte()) for _ in range(reader.uleb())]
        results = [value_type(reader.byte()) for _ in range(reader.uleb())]
        types.append("(%s) -> (%s)" % (", ".join(params), ", ".join(results)))
    return types


def describe_import(reader, kind, types):
    if kind == "func":
        return types[reader.uleb()]
    if kind == "table":
        element = value_type(reader.byte())
        minimum, maximum = reader.limits()
        return "%s min=%d%s" % (element, minimum, "" if maximum is None else " max=%d" % maximum)
    if kind == "memory":
        minimum, maximum = reader.limits()
        return "pages min=%d%s" % (minimum, "" if maximum is None else " max=%d" % maximum)
    if kind == "global":
        content = value_type(reader.byte())
        mutable = reader.byte()
        return ("mut " if mutable else "") + content
    if kind == "tag":
        reader.byte()
        return types[reader.uleb()]
    raise ValueError("unknown import kind %s" % kind)


def read_dylink(reader):
    info = {"needed": [], "weak_imports": set(), "mem_size": 0, "table_size": 0}
    while not reader.at_end():
        subsection = reader.byte()
        size = reader.uleb()
        sub = Reader(reader.data, reader.offset, reader.offset + size)
        if subsection == DYLINK_MEM_INFO:
            info["mem_size"] = sub.uleb()
            info["mem_align"] = sub.uleb()
            info["table_size"] = sub.uleb()
            info["table_align"] = sub.uleb()
        elif subsection == DYLINK_NEEDED:
            info["needed"] = [sub.name() for _ in range(sub.uleb())]
        elif subsection == DYLINK_IMPORT_INFO:
            for _ in range(sub.uleb()):
                module, field, flags = sub.name(), sub.name(), sub.uleb()
                if flags & WASM_SYMBOL_BINDING_WEAK:
                    info["weak_imports"].add((module, field))
        reader.offset += size
    return info


def read_module(path):
    data = Path(path).read_bytes()
    if data[:4] != b"\0asm":
        raise ValueError("%s is not a WebAssembly module" % path)
    reader = Reader(data, 8)
    types, imports, exports, function_types, global_types = [], [], [], [], []
    imported_functions = 0
    dylink = None
    while not reader.at_end():
        section = reader.byte()
        size = reader.uleb()
        body = Reader(data, reader.offset, reader.offset + size)
        if section == 0:
            name = body.name()
            if name == "dylink.0":
                dylink = read_dylink(body)
        elif section == SECTION_TYPE:
            types = read_types(body)
        elif section == SECTION_IMPORT:
            for _ in range(body.uleb()):
                module, field = body.name(), body.name()
                kind = EXTERNAL_KINDS[body.byte()]
                description = describe_import(body, kind, types)
                if kind == "func":
                    imported_functions += 1
                elif kind == "global":
                    global_types.append(description)
                imports.append((module, field, kind, description))
        elif section == SECTION_FUNCTION:
            function_types = [body.uleb() for _ in range(body.uleb())]
        elif section == SECTION_GLOBAL:
            for _ in range(body.uleb()):
                content = value_type(body.byte())
                mutable = body.byte()
                body.skip_constant_expression()
                global_types.append(("mut " if mutable else "") + content)
        elif section == SECTION_EXPORT:
            for _ in range(body.uleb()):
                field = body.name()
                kind = EXTERNAL_KINDS[body.byte()]
                index = body.uleb()
                exports.append((field, kind, index))
        reader.offset += size
    import_types = [description for _, _, kind, description in imports if kind == "func"]
    described = []
    for field, kind, index in exports:
        if kind == "func":
            if index < imported_functions:
                description = import_types[index]
            else:
                description = types[function_types[index - imported_functions]]
        elif kind == "global":
            description = global_types[index]
        else:
            description = ""
        described.append((field, kind, description))
    return {"imports": imports, "exports": described, "dylink": dylink}


def main(argv):
    if len(argv) != 1:
        print(__doc__.strip())
        return 2
    module = read_module(argv[0])
    dylink = module["dylink"]
    if dylink is not None:
        print("dylink.0 mem_size=%d table_size=%d needed=%s"
              % (dylink["mem_size"], dylink["table_size"], ",".join(dylink["needed"]) or "-"))
    weak = dylink["weak_imports"] if dylink else set()
    for module_name, field, kind, description in module["imports"]:
        marker = " weak" if (module_name, field) in weak else ""
        print("import %s.%s %s %s%s" % (module_name, field, kind, description, marker))
    for field, kind, description in module["exports"]:
        print("export %s %s %s" % (field, kind, description))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
