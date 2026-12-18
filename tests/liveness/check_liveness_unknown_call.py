#!/usr/bin/env python3
import glob
import json
import os
import re
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GEN = os.path.join(ROOT, "build", "gen")
WORK = os.path.join(ROOT, "build", "work", "liveness-s1", "control")
TOOL = os.path.join(ROOT, "tools", "liveness.py")
CALL_NAME = "zz_not_a_known_helper"
CALL_LINE = CALL_NAME + "(c);"
INVENTED_HAND = "hand_ABCDEF"
BLOCK_ADDR = 0x0194E2
SINGLE_BLOCK_ADDR = 0x000372
CALL_STMT_FN = "fn_016E6A"
BLOCK_RE = re.compile(
    r"(?m)^[ \t]*L_([0-9A-F]{6}): INSN\(0x[0-9A-F]+, \d+\) \{")


def fail(reason):
    print("FAIL: check-liveness-unknown-call %s" % reason)
    return 1


def copy_generated(dest):
    os.makedirs(dest)
    sources = sorted(glob.glob(os.path.join(GEN, "gen_[0-9]*.c")))
    if not sources:
        raise RuntimeError("no generated C in build/gen (run ./dev translate)")
    for path in sources:
        shutil.copy2(path, os.path.join(dest, os.path.basename(path)))
    for name in ("functions.json", "ramcode_ff9000.bin", "gen.h"):
        source = os.path.join(GEN, name)
        if os.path.exists(source):
            shutil.copy2(source, os.path.join(dest, name))
        elif name != "ramcode_ff9000.bin":
            raise RuntimeError("missing build/gen/%s" % name)


def block_copies(dest, wanted):
    copies = []
    for path in sorted(glob.glob(os.path.join(dest, "gen_[0-9]*.c"))):
        with open(path, "r", encoding="utf-8") as handle:
            text = handle.read()
        for match in BLOCK_RE.finditer(text):
            if int(match.group(1), 16) != wanted:
                continue
            start = match.end()
            depth = 1
            index = start
            while depth:
                char = text[index]
                if char == "{":
                    depth += 1
                elif char == "}":
                    depth -= 1
                index += 1
            copies.append((path, text, start, index - 1,
                           text[start:index - 1]))
    return copies


def plant_in_copy(dest, later):
    copies = block_copies(dest, BLOCK_ADDR)
    if not copies:
        raise RuntimeError("block %06X not found in copied generated C"
                           % BLOCK_ADDR)
    first_path = copies[0][0]
    if later:
        other = next((item for item in copies if item[0] != first_path), None)
        if other is None:
            raise RuntimeError("block %06X has no later copy in another file"
                               % BLOCK_ADDR)
        path, text, start, end, block = other
    else:
        path, text, start, end, block = copies[0]
    old = "uint32_t src0 = 0x0000007Fu;"
    new = "uint32_t src0 = 0x0000007Fu + %s(c);" % CALL_NAME
    if old not in block:
        raise RuntimeError("expression not found in block %06X" % BLOCK_ADDR)
    pos = text.index(old, start, end)
    updated = text[:pos] + new + text[pos + len(old):]
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(updated)
    return "%s line %d" % (
        os.path.basename(path), text.count("\n", 0, pos) + 1)


def plant_after_call(dest):
    pattern = re.compile(
        r"(?m)^([ \t]*)%s\(c\);\n" % CALL_STMT_FN)
    for path in sorted(glob.glob(os.path.join(dest, "gen_[0-9]*.c"))):
        with open(path, "r", encoding="utf-8") as handle:
            text = handle.read()
        match = pattern.search(text)
        if not match:
            continue
        pos = match.end()
        updated = text[:pos] + match.group(1) + CALL_LINE + "\n" \
            + text[pos:]
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(updated)
        return "%s line %d" % (
            os.path.basename(path), text.count("\n", 0, pos) + 1)
    raise RuntimeError("call statement to %s not found" % CALL_STMT_FN)


def plant_single_hand(dest):
    copies = block_copies(dest, SINGLE_BLOCK_ADDR)
    if len(copies) != 1:
        raise RuntimeError("block %06X has %d copies, expected one"
                           % (SINGLE_BLOCK_ADDR, len(copies)))
    path, text, start, end, block = copies[0]
    pattern = re.compile(r"(?m)^([ \t]*)fn_[0-9A-F]{6}\(c\);\n")
    match = pattern.search(block)
    if not match:
        raise RuntimeError("call statement not found in single-copy block %06X"
                           % SINGLE_BLOCK_ADDR)
    pos = start + match.end()
    insert = match.group(1) + INVENTED_HAND + "(c);\n"
    updated = text[:pos] + insert + text[pos:]
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(updated)
    return "%s line %d" % (
        os.path.basename(path), text.count("\n", 0, pos) + 1)


def run_tool(gen_dir):
    return subprocess.run(
        [sys.executable, TOOL, "table", "--gen-dir", gen_dir],
        cwd=ROOT, capture_output=True, text=True)


def last_line(result):
    lines = result.stdout.strip().splitlines()
    return lines[-1] if lines else ""


def main():
    try:
        if os.path.isdir(WORK):
            shutil.rmtree(WORK)
        shapes = (
            ("first-copy", lambda dest: plant_in_copy(dest, later=False),
             CALL_NAME),
            ("later-copy", lambda dest: plant_in_copy(dest, later=True),
             CALL_NAME),
            ("after-call", plant_after_call, CALL_NAME),
            ("single-hand", plant_single_hand, INVENTED_HAND),
        )
        for name, plant, expected in shapes:
            dest = os.path.join(WORK, name)
            copy_generated(dest)
            location = plant(dest)
            result = run_tool(dest)
            line = last_line(result)
            if result.returncode != 1:
                return fail("%s plant exited %d, last line: %r (inserted %s)"
                            % (name, result.returncode, line, location))
            if not line.startswith("FAIL: liveness unknown_calls=1") \
                    or expected not in line:
                return fail("%s plant last line: %r (inserted %s)"
                            % (name, line, location))

        clean = os.path.join(WORK, "clean")
        copy_generated(clean)
        result = run_tool(clean)
        line = last_line(result)
        if result.returncode != 0:
            return fail("clean copy exited %d, last line: %r"
                        % (result.returncode, line))
        if not line.startswith("PASS: liveness "):
            return fail("clean copy last line: %r" % line)
        print("PASS: check-liveness-unknown-call planted=4/4 clean=pass")
        return 0
    except Exception as error:
        return fail(error)


if __name__ == "__main__":
    sys.exit(main())
