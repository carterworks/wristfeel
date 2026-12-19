#!/usr/bin/env python3
"""check-z80 parity: translator/z80 (ristar-z80-translate) against tools/z80/translate.py.

    ./dev -- python3 tests/translator/check_z80.py [--no-rom]

Both tools run on the same inputs, each into a fresh directory under
build/work/translator-parity/z80/<case>/{python,rust}; the exit code, stdout,
stderr, the set of file names and every file's bytes must be identical.  An
uncaught Python exception is compared by the first and last lines of its
traceback, the only lines the Rust binary reproduces (the frames name Python
files).  --no-rom uses only inputs made here, so CI can run it without a ROM.

Only counts, case names, file names and offsets are printed (AGENTS rule 15).
"""

import argparse
import contextlib
import hashlib
import importlib.util
import io
import os
import random
import resource
import shutil
import subprocess
import sys
import time
import traceback

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TRANSLATOR = os.path.join(ROOT, "translator")
CARGO_RELEASE = os.path.join(ROOT, "build", "cargo", "release")
WORK = os.path.join(ROOT, "build", "work", "translator-parity")
ROM = os.path.join(ROOT, "rom", "ristar.md")
PY_TOOL = os.path.join(ROOT, "tools", "z80", "translate.py")
DB = os.path.join(ROOT, "db", "z80")

sys.path.insert(0, os.path.join(ROOT, "tools"))
sys.path.insert(0, os.path.join(ROOT, "tests", "z80"))

from z80.analysis import analyze  # noqa: E402
from z80.decode import decode  # noqa: E402

TRACEBACK = b"Traceback (most recent call last):"
RECURSION = b"maximum recursion depth exceeded"
STATE_EXPLOSION = b"FAIL: z80-translate state explosion at "

# Inputs on which CPython reaches its 1000-frame recursion limit inside the
# analysis walk (one nested walk() per loop iteration while a tracked register
# keeps changing); the Rust walk is iterative and stops at MAX_STATES instead.
# Each entry is checked to still behave so: Python hits the limit, Rust
# reports the state explosion.  The real ROM's walk needs a limit of 33.
PYTHON_RECURSION_LIMIT = {
    "program-resume_mix": "djnz loop storing through an incrementing HL",
}
CHILD_MEMORY = 2 << 30


class Mismatch(Exception):
    pass


def child_env():
    env = dict(os.environ)
    # The Rust binaries format argparse messages for argparse's default width
    # and never colour them, so the Python child gets the same conditions.
    for name in ("COLUMNS", "LINES", "FORCE_COLOR", "PYTHON_COLORS"):
        env.pop(name, None)
    env["NO_COLOR"] = "1"
    return env


def build(package, binary):
    result = subprocess.run(
        ["cargo", "build", "--release", "-j", "4", "-p", package, "--bin", binary],
        cwd=TRANSLATOR, capture_output=True, text=True)
    if result.returncode != 0:
        sys.stdout.write(result.stderr)
        raise Mismatch("cargo build of %s failed" % binary)
    return os.path.join(CARGO_RELEASE, binary)


class Run:
    def __init__(self, code, stdout, stderr, files):
        self.code = code
        self.stdout = stdout
        self.stderr = stderr
        self.files = files


def collect_files(directory):
    files = {}
    if not os.path.isdir(directory):
        return files
    for parent, _, names in os.walk(directory):
        for name in names:
            path = os.path.join(parent, name)
            with open(path, "rb") as handle:
                files[os.path.relpath(path, directory)] = handle.read()
    return files


def limit_memory():
    resource.setrlimit(resource.RLIMIT_AS, (CHILD_MEMORY, CHILD_MEMORY))


def run_process(argv, out_dir):
    result = subprocess.run(argv, cwd=ROOT, capture_output=True, env=child_env(),
                            preexec_fn=limit_memory)
    return Run(result.returncode, result.stdout, result.stderr, collect_files(out_dir))


def difference_at(first, second):
    limit = min(len(first), len(second))
    offset = next((i for i in range(limit) if first[i] != second[i]), limit)
    line = first[:offset].count(b"\n") + 1
    return "byte %d (line %d, lengths %d/%d)" % (offset, line, len(first), len(second))


def stderr_key(stderr):
    if stderr.startswith(TRACEBACK):
        lines = stderr.rstrip(b"\n").split(b"\n")
        return lines[0] + b"\n" + lines[-1]
    return stderr


def compare(case, python, rust, python_dir=None, rust_dir=None):
    def normal(text, directory):
        if directory is None:
            return text
        return text.replace(os.path.relpath(directory, ROOT).encode(), b"<OUT>")

    if python.code != rust.code:
        raise Mismatch("%s: exit code python=%s rust=%s" % (case, python.code, rust.code))
    first, second = normal(python.stdout, python_dir), normal(rust.stdout, rust_dir)
    if first != second:
        raise Mismatch("%s: stdout differs at %s" % (case, difference_at(first, second)))
    first = stderr_key(normal(python.stderr, python_dir))
    second = stderr_key(normal(rust.stderr, rust_dir))
    if first != second:
        raise Mismatch("%s: stderr differs at %s" % (case, difference_at(first, second)))
    if set(python.files) != set(rust.files):
        only_python = sorted(set(python.files) - set(rust.files))
        only_rust = sorted(set(rust.files) - set(python.files))
        raise Mismatch("%s: file names differ, only python %s, only rust %s"
                       % (case, only_python, only_rust))
    for name in sorted(python.files):
        if python.files[name] != rust.files[name]:
            raise Mismatch("%s: %s differs at %s"
                           % (case, name, difference_at(python.files[name], rust.files[name])))
    return len(python.files)


class Cases:
    """Runs each case both ways in fresh directories and tallies the result."""

    def __init__(self, rust_binary, area):
        self.rust_binary = rust_binary
        self.area = os.path.join(WORK, area)
        shutil.rmtree(self.area, ignore_errors=True)
        os.makedirs(self.area)
        self.runs = 0
        self.files = 0
        self.recursion_limit = 0
        self.failures = []

    def directory(self, case, *parts):
        path = os.path.join(self.area, case, *parts)
        os.makedirs(path, exist_ok=True)
        return path

    def both(self, case, make_args, python_argv0):
        """`make_args(out_dir)` gives the arguments for a run writing under out_dir."""
        python_dir = self.directory(case, "python")
        rust_dir = self.directory(case, "rust")
        python = run_process(python_argv0 + make_args(python_dir), python_dir)
        rust = run_process([self.rust_binary] + make_args(rust_dir), rust_dir)
        if case in PYTHON_RECURSION_LIMIT:
            self.check_recursion_limit(case, python, rust)
            return
        self.check(case, python, rust, python_dir, rust_dir)

    def check_recursion_limit(self, case, python, rust):
        self.runs += 1
        python_hit = RECURSION in python.stdout or RECURSION in python.stderr
        rust_stopped = rust.code == 1 and rust.stdout.startswith(STATE_EXPLOSION)
        if python_hit and rust_stopped:
            self.recursion_limit += 1
        else:
            self.failures.append("%s: listed in PYTHON_RECURSION_LIMIT but python_hit=%s "
                                 "rust_state_explosion=%s" % (case, python_hit, rust_stopped))

    def check(self, case, python, rust, python_dir=None, rust_dir=None):
        self.runs += 1
        try:
            self.files += compare(case, python, rust, python_dir, rust_dir)
        except Mismatch as error:
            self.failures.append(str(error))


def rel(path):
    return os.path.relpath(path, ROOT)


def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as handle:
        handle.write(data if isinstance(data, bytes) else data.encode("utf-8"))


# ---------------------------------------------------------------- inputs

def program_image(chunks):
    size = max(start + len(data) for start, data in chunks.items())
    image = bytearray(size)
    for start, data in chunks.items():
        image[start:start + len(data)] = data
    return bytes(image)


INTERESTING = [0x0000, 0x0010, 0x0087, 0x0100, 0x02DB, 0x02DC, 0x1000, 0x1FEA, 0x1FF6,
               0x1FFF, 0x4000, 0x4001, 0x4002, 0x4003, 0x6000, 0x7F11, 0x8000, 0x9000,
               0xFFFF]


def random_program(rng, size):
    """Random documented instructions whose transfers only go forward, to
    instruction starts (or out of the image), so no walk recurses without
    bound; most 16-bit operands are addresses the analysis classifies."""
    insns = []
    length = 0
    while length < size - 4:
        data = bytes(rng.randrange(256) for _ in range(4))
        if rng.random() < 0.08:
            data = bytes([rng.choice([0x76, 0xC9, 0x18, 0xC3, 0xCD, 0xC4, 0x10, 0x20]),
                          0, 0, 0])
        try:
            insn = decode(data + bytes(4), 0)
        except Exception:
            continue
        if insn.op == "rst" or (insn.op == "jp" and insn.dst) or insn.src == "sp":
            continue
        raw = bytearray(data[:insn.length])
        if insn.op not in ("jp", "call", "block") and insn.imm is not None \
                and insn.length >= 3 and rng.random() < 0.8:
            value = rng.choice(INTERESTING)
            raw[-2:] = bytes([value & 0xFF, value >> 8])
        insns.append((length, raw, insn))
        length += len(raw)
    starts = [offset for offset, _, _ in insns]
    for offset, raw, insn in insns:
        if insn.op in ("jp", "call") and insn.target is not None:
            forward = [start for start in starts if start > offset]
            if forward and rng.random() < 0.98:
                target = rng.choice(forward)
            else:
                target = size + rng.randrange(0x100)
            raw[-2:] = bytes([target & 0xFF, target >> 8])
        elif insn.op in ("jr", "djnz"):
            reachable = [start - offset - 2 for start in starts
                         if 0 <= start - offset - 2 <= 127]
            raw[1] = rng.choice(reachable) if reachable else 0
    code = b"".join(bytes(raw) for _, raw, _ in insns)
    return code + b"\x76" * (size - len(code)), starts


PATCHED_OPERANDS = [
    ("06 22", [1]), ("C6 01", [1]), ("21 34 12", [2]), ("DD 36 05 66", [2, 3]),
    ("DD 7E 03", [2]), ("D3 10", [1]), ("DB 11", [1]), ("3A 00 40", [1, 2]),
    ("2A 00 60", [2]), ("FD CB 02 46", [2]), ("DD 34 01", [2]), ("ED 4B 00 20", [3]),
    ("32 EA 1F", [1]), ("FE 05", [1]), ("DD CB 01 16", [2]), ("36 01", [1]),
]


def patched_operands_program():
    """`ld (nn),a` into one or two operand bytes of each instruction kind whose
    operands the emitter reads from memory when they are patched."""
    prologue_length = 2 + 3 * sum(len(offsets) for _, offsets in PATCHED_OPERANDS)
    body = bytearray()
    targets = []
    for text, offsets in PATCHED_OPERANDS:
        start = prologue_length + len(body)
        targets.extend(start + offset for offset in offsets)
        body += bytes.fromhex(text)
    prologue = bytearray(b"\x3E\x11")
    for target in targets:
        prologue += bytes([0x32, target & 0xFF, target >> 8])
    return {0: (bytes(prologue) + bytes(body) + b"\x76").hex()}


HANDWRITTEN = {
    "push-ret": {0: "21 10 00 E5 C9", 0x10: "76"},
    "jp-hl-known": {0: "21 08 00 E9", 8: "76"},
    "jp-ix-unknown": {0: "DD E9"},
    "jp-iy-known": {0: "FD 21 06 00 FD E9 76"},
    "rst-in-image": {0: "CF 76", 8: "C9"},
    "rst-out-of-image": {0: "FF"},
    "ldir-ym-to-bank": {0: "21 00 40 11 00 60 01 04 00 ED B0 76"},
    "lddr-256": {0: "21 FF 1F 11 00 90 01 00 01 ED B8 76"},
    "cpir-257": {0: "21 00 00 01 01 01 ED B1 76"},
    "otir-inir": {0: "21 EA 1F 06 03 0E 10 ED B3 ED B2 ED A2 ED AB 76"},
    "exx-ex-de-hl": {0: "21 F6 1F 11 00 40 EB 77 1A D9 7E EB 70 76"},
    "add-hl-sp": {0: "39 76"},
    "add-ix-sp": {0: "DD 39 76"},
    "add-iy-iy": {0: "FD 21 00 20 FD 29 FD 7E 05 76"},
    "ret-cc-empty": {0: "C0 76"},
    "interrupt-modes": {0: "ED 56 FB F3 ED 5E ED 46 76"},
    "ports": {0: "DB 10 D3 7F ED 78 ED 79 76"},
    "djnz-loop": {0: "06 04 10 FE 76"},
    "call-loop": {0: "06 03 CD 08 00 10 FB 76", 8: "C9"},
    "code-writes": {0: "3E 01 32 01 00 21 03 00 36 7E DD 21 00 00 DD 77 08 76"},
    "inc-bc-de-wrap": {0: "01 FF FF 03 11 00 00 1B 02 12 76"},
    "ld-b-c-tracking": {0: "01 00 00 06 40 0E 01 02 16 60 1E 00 12 76"},
    "sp-swap": {0: "21 00 40 E3 77 DD E3 FD E3 76"},
    "ld16-mem-pairs": {0: "2A 00 40 ED 4B 00 60 DD 2A 00 40 77 0A DD 77 00 76"},
    "patched-operands": patched_operands_program(),
}


def synthetic_db(directory, image, entries, selfmod_ranges, rom_prefix=0x200,
                 image_text=None, entries_text=None, selfmod_text=None):
    rom = bytes((i * 7 + 3) & 0xFF for i in range(rom_prefix)) + image + bytes(64)
    write(os.path.join(directory, "rom.bin"), rom)
    sha1 = hashlib.sha1(image).hexdigest()
    if image_text is None:
        image_text = ("# synthetic image\n%06X %04X %X %s synthetic\n"
                      % (rom_prefix, 0, len(image), sha1))
    if entries_text is None:
        entries_text = "".join("%04X entry%d\n" % (entry, index)
                               for index, entry in enumerate(entries))
    if selfmod_text is None:
        selfmod_text = "".join("%04X %04X written\n" % (start, end)
                               for start, end in selfmod_ranges)
    db = os.path.join(directory, "db")
    for name, text in (("image.txt", image_text), ("entries.txt", entries_text),
                       ("selfmod.txt", selfmod_text)):
        if text is not False:
            write(os.path.join(db, name), text)
    return os.path.join(directory, "rom.bin"), db


def written_addresses(image, entries):
    try:
        analysis = analyze(image, 0, entries)
    except Exception:
        return None
    return sorted({addr for _, addr, _ in analysis.code_writes})


# ---------------------------------------------------------------- sections

def translate_args(rom, db, extra=()):
    def make(out_dir):
        return ["--rom", rel(rom), "--db", rel(db), "--out", rel(os.path.join(out_dir, "out")),
                "--gen", rel(os.path.join(out_dir, "gen"))] + list(extra)
    return make


def real_rom_cases(cases):
    cases.both("rom-translate", translate_args(ROM, DB), [sys.executable, PY_TOOL])
    cases.both("rom-translate-quiet", translate_args(ROM, DB, ["--quiet"]),
               [sys.executable, PY_TOOL])
    with open(os.path.join(DB, "image.txt"), encoding="utf-8") as handle:
        image_text = handle.read()
    with open(os.path.join(DB, "entries.txt"), encoding="utf-8") as handle:
        entries_text = handle.read()
    with open(os.path.join(DB, "selfmod.txt"), encoding="utf-8") as handle:
        selfmod_text = handle.read()
    content = [line for line in selfmod_text.splitlines()
               if line.strip() and not line.startswith("#")]
    image_fields = [line for line in image_text.splitlines()
                    if line.strip() and not line.startswith("#")][0].split()

    def edited(case, image=None, entries=None, selfmod=None):
        db = os.path.join(cases.area, case, "input", "db")
        for name, text, default in (("image.txt", image, image_text),
                                    ("entries.txt", entries, entries_text),
                                    ("selfmod.txt", selfmod, selfmod_text)):
            text = default if text is None else text
            if text is not False:
                write(os.path.join(db, name), text)
        cases.both(case, translate_args(ROM, db), [sys.executable, PY_TOOL])

    edited("rom-sha-mismatch", image=" ".join(image_fields[:3] + ["0" * 40, "driver"]) + "\n")
    edited("rom-past-end", image=" ".join(["3FFFF0", "0000", "100", "0" * 40, "x"]) + "\n")
    edited("rom-selfmod-missing-line", selfmod="\n".join(content[1:]) + "\n")
    edited("rom-selfmod-extra-range", selfmod=selfmod_text + "0200 0201 not written\n")
    edited("rom-selfmod-twice", selfmod=selfmod_text + content[0] + "\n")
    edited("rom-selfmod-empty", selfmod="")
    edited("rom-selfmod-wide", selfmod="0000 30000 everything\n")
    edited("rom-entries-missing", entries=False)
    edited("rom-entries-bad-hex", entries="00G0 reset\n")
    for entry in (0x0001, 0x0066, 0x0100, 0x02DC, 0x0400, 0x1000, 0x165A, 0x165B, 0x2000,
                  -1):
        edited("rom-entry-%s" % ("%04X" % entry if entry >= 0 else "minus1"),
               entries=entries_text + "%s extra\n" % ("%04X" % entry if entry >= 0 else "-1"))
    missing_rom = os.path.join(cases.area, "no-such-rom.md")
    cases.both("rom-missing-file", translate_args(missing_rom, DB), [sys.executable, PY_TOOL])


def synthetic_cases(cases):
    import programs as program_table
    for case in program_table.PROGRAMS:
        chunks = {int(start): bytes.fromhex(text) for start, text in case["chunks"].items()}
        image = program_image(chunks)
        directory = os.path.join(cases.area, "program-%s" % case["name"], "input")
        rom, db = synthetic_db(directory, image, [min(chunks)], [])
        cases.both("program-%s" % case["name"], translate_args(rom, db), [sys.executable, PY_TOOL])

    for name, text_chunks in HANDWRITTEN.items():
        chunks = {start: bytes.fromhex(text) for start, text in text_chunks.items()}
        image = program_image(chunks)
        for variant in ("plain", "selfmod"):
            ranges = []
            if variant == "selfmod":
                written = written_addresses(image, [0])
                if not written:
                    continue
                ranges = [(addr, addr + 1) for addr in written]
            case = "hand-%s-%s" % (name, variant)
            rom, db = synthetic_db(os.path.join(cases.area, case, "input"), image, [0], ranges)
            cases.both(case, translate_args(rom, db), [sys.executable, PY_TOOL])

    rng = random.Random(0x280)
    for index in range(70):
        size = rng.choice([48, 200, 0x2DC, 0x400, 0x900])
        image, starts = random_program(rng, size)
        entries = [0] + rng.sample(starts, min(len(starts), rng.randrange(3)))
        for variant in ("plain", "selfmod"):
            ranges = []
            if variant == "selfmod":
                written = written_addresses(image, entries)
                if not written:
                    continue
                ranges = [(addr, addr + 1) for addr in written]
            case = "random-%02d-%s" % (index, variant)
            rom, db = synthetic_db(os.path.join(cases.area, case, "input"), image, entries,
                                   ranges)
            cases.both(case, translate_args(rom, db), [sys.executable, PY_TOOL])


def db_error_cases(cases):
    image = program_image({0: bytes.fromhex("3E 42 32 00 40 21 00 60 36 01 C3 00 00")})
    sha1 = hashlib.sha1(image).hexdigest()
    good_image = "0200 0000 %X %s t\n" % (len(image), sha1)
    variants = {
        "image-missing": dict(image_text=False),
        "image-four-fields": dict(image_text="0200 0000 %X %s\n" % (len(image), sha1)),
        "image-comments-only": dict(image_text="# nothing\n\n   # still nothing\n"),
        "image-bad-hex": dict(image_text="02X0 0000 %X %s t\n" % (len(image), sha1)),
        "image-sha-mismatch": dict(image_text="0200 0000 %X %s t\n" % (len(image), "1" * 40)),
        "image-upper-sha": dict(image_text="0200 0000 %X %s t\n" % (len(image), sha1.upper())),
        "image-past-end": dict(image_text="0200 0000 FFFF %s t\n" % sha1),
        "image-negative-source": dict(image_text="-10 0000 10 %s t\n" % sha1),
        "image-crlf-ff-nbsp": dict(image_text="# c\r\n\x0c\r\n0x200 0 %X\t%s t\r\n"
                                   % (len(image), sha1)),
        "image-base-hex-prefix": dict(image_text="0200 0x_1000 %X %s t\n" % (len(image), sha1)),
        "image-not-utf8": dict(image_text=b"# \xff\n" + good_image.encode()),
        "entries-missing": dict(entries_text=False),
        "entries-empty": dict(entries_text="# none\n"),
        "entries-one-field": dict(entries_text="0000\n"),
        "entries-bad-hex": dict(entries_text="zz entry\n"),
        "entries-beyond-image": dict(entries_text="0000 a\n4000 b\n"),
        "entries-negative": dict(entries_text="-1 a\n"),
        "entries-separators": dict(entries_text="0000 x\n0000\x1ca b\n"),
        "selfmod-missing": dict(selfmod_text=False),
        "selfmod-one-field": dict(selfmod_text="0003\n"),
        "selfmod-empty-range": dict(selfmod_text="0004 0004 x\n"),
        "selfmod-twice": dict(selfmod_text="0003 0005 a\n0004 0006 b\n"),
        "selfmod-unwritten": dict(selfmod_text="0003 0004 not written\n"),
        "selfmod-bad-hex": dict(selfmod_text="0003 00g4\n"),
    }
    for name, overrides in variants.items():
        directory = os.path.join(cases.area, name, "input")
        rom, db = synthetic_db(directory, image, [0], [], **overrides)
        cases.both(name, translate_args(rom, db), [sys.executable, PY_TOOL])

    directory = os.path.join(cases.area, "paths", "input")
    rom, db = synthetic_db(directory, image, [0], [])
    db_is_file = os.path.join(directory, "db-file")
    write(db_is_file, "not a directory")
    cases.both("db-is-a-file", translate_args(rom, db_is_file), [sys.executable, PY_TOOL])
    image_dir_db = os.path.join(directory, "db-image-dir")
    shutil.copytree(db, image_dir_db)
    os.remove(os.path.join(image_dir_db, "image.txt"))
    os.makedirs(os.path.join(image_dir_db, "image.txt"))
    cases.both("image-is-a-directory", translate_args(rom, image_dir_db),
               [sys.executable, PY_TOOL])

    def out_is_file(out_dir):
        blocker = os.path.join(out_dir, "blocker")
        write(blocker, "file")
        return ["--rom", rel(rom), "--db", rel(db), "--out", rel(blocker),
                "--gen", rel(os.path.join(out_dir, "gen"))]
    cases.both("out-is-a-file", out_is_file, [sys.executable, PY_TOOL])


def cli_cases(cases):
    missing_db = rel(os.path.join(cases.area, "no-such-db"))
    argument_sets = [
        ["--db", missing_db], ["--foo"], ["x", "y"], ["--one"], ["--o", "1"], ["--o=1"], ["--cov=1"], ["--at"],
        ["--one", "00", "--at=zz"], ["-h"], ["--help"], ["--h"], ["--he", "--x"],
        ["--one", "00", "--out=", "--", "x"], ["--q=1"], ["--out=", "--one", "--", "00"],
        ["--x", "--cov=2"], ["--out=", "--one", "00", "-h=1"], ["-x"], ["-"],
        ["--out=", "--one", "00", "--one=11"], ["--out=", "--one", ""],
        ["--out=", "--at", "-5", "--one", "00"], ["--out=", "--one", "00", "--at", "-a b"],
        ["--out=", "--on=1", "--x=1"], ["--out=", "--one", "00", "--", "--"],
        ["--out=", "--one", "00", "--at", "--", "5"], ["--out=", "--one", "-"],
        ["--out=", "--one", "0x36,0x12", "--name", "named"], ["--out=", "--one", "3G"],
        ["--out=", "--one", "123"], ["--out=", "--one", "36\t12\x0b"], ["--out=", "--one", "é"],
        ["--out=", "--one", "cb 30"], ["--out=", "--one", "dd"], ["--out=", "--one", "00",
                                                                  "--at", " +0x_1f "],
        ["--out=", "--one", "00", "--at", "1__0"], ["--out=", "--coverage"],
        ["--out=", "--coverage", "--one", "00"],
    ]
    for index, arguments in enumerate(argument_sets):
        cases.both("cli-%02d" % index, lambda _out, arguments=arguments: list(arguments),
                   [sys.executable, PY_TOOL])

    def one_to_file(out_dir):
        return ["--one", "DD 36 05 66", "--at", "2000", "--name", "z80_file",
                "--out", rel(os.path.join(out_dir, "sub", "one.c"))]
    cases.both("one-to-file", one_to_file, [sys.executable, PY_TOOL])

    def coverage_to_file(out_dir):
        return ["--coverage", "--out", rel(os.path.join(out_dir, "deeper", "cov.c"))]
    cases.both("coverage-to-file", coverage_to_file, [sys.executable, PY_TOOL])


def one_inputs():
    fills = [(0x34, 0x12, 0x56), (0x80, 0xFF, 0x7F), (0x00, 0x00, 0x00)]
    inputs = []
    for opcode in range(256):
        for fill in fills:
            inputs.append(bytes([opcode]) + bytes(fill))
        inputs.append(bytes([opcode]))
    for prefix in (0xCB, 0xED):
        for opcode in range(256):
            inputs.append(bytes([prefix, opcode, 0x34, 0x12]))
            inputs.append(bytes([prefix, opcode]))
    for prefix in (0xDD, 0xFD):
        for opcode in range(256):
            inputs.append(bytes([prefix, opcode, 0x05, 0x66]))
            inputs.append(bytes([prefix, opcode, 0xFB, 0x80]))
            inputs.append(bytes([prefix, opcode]))
            for disp in (0x00, 0x7F, 0x80):
                inputs.append(bytes([prefix, 0xCB, disp, opcode]))
    return inputs


AT_VALUES = ["1000", "0", "FFFF", "FFFE", "10000", "-1", "0x2a", "7ff0"]


def load_python_tool():
    spec = importlib.util.spec_from_file_location("z80_translate_tool", PY_TOOL)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def run_in_process(module, argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        try:
            code = module.main(argv)
        except SystemExit as error:
            code = error.code if isinstance(error.code, int) else 0
        except Exception as error:
            err.write(TRACEBACK.decode() + "\n")
            err.write("".join(traceback.format_exception_only(error)))
            code = 1
    return Run(code, out.getvalue().encode(), err.getvalue().encode(), {})


def one_sweep(cases):
    """Every opcode with its prefixes and several operand fills through `--one`;
    the Python tool runs in this process (its own `main`), the Rust binary as
    a process."""
    module = load_python_tool()
    inputs = one_inputs()
    for index, data in enumerate(inputs):
        text = " ".join("%02X" % byte for byte in data)
        argv = ["--one", text, "--at", AT_VALUES[index % len(AT_VALUES)], "--out", ""]
        if index % 97 == 0:
            argv += ["--name", "z80_case_%d" % index]
        python = run_in_process(module, argv)
        result = subprocess.run([cases.rust_binary] + argv, cwd=ROOT, capture_output=True,
                                env=child_env())
        rust = Run(result.returncode, result.stdout, result.stderr, {})
        cases.check("one-%04d" % index, python, rust)
    return len(inputs)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--no-rom", action="store_true",
                        help="skip the cases that read rom/ristar.md")
    args = parser.parse_args()
    start = time.time()
    try:
        binary = build("z80", "ristar-z80-translate")
    except Mismatch as error:
        print("FAIL: check-z80 %s" % error)
        return 1
    cases = Cases(binary, "z80")
    sections = []
    if not args.no_rom:
        if not os.path.exists(ROM):
            print("FAIL: check-z80 %s is missing (use --no-rom to skip the ROM cases)" % rel(ROM))
            return 1
        real_rom_cases(cases)
        sections.append("rom")
    for name, section in (("synthetic", synthetic_cases), ("db-errors", db_error_cases),
                          ("cli", cli_cases)):
        before = cases.runs
        section(cases)
        print("%s: %d cases" % (name, cases.runs - before))
        sections.append(name)
    one = one_sweep(cases)
    print("one: %d instruction encodings" % one)
    for failure in cases.failures[:20]:
        print("mismatch %s" % failure)
    elapsed = time.time() - start
    summary = "files=%d runs=%d one=%d python_recursion_limit=%d rom=%s seconds=%.0f" % (
        cases.files, cases.runs, one, cases.recursion_limit, "no" if args.no_rom else "yes",
        elapsed)
    if cases.failures:
        print("FAIL: check-z80 %d mismatches %s" % (len(cases.failures), summary))
        return 1
    print("PASS: check-z80 %s" % summary)
    return 0


if __name__ == "__main__":
    sys.exit(main())
