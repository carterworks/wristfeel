"""The translator's 68000 decoder, asked over a pipe."""

import functools
import json
import os
import subprocess
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
TRANSLATOR = ROOT / "build/cargo/release/ristar-translator"
CC_NAMES = ("t", "f", "hi", "ls", "cc", "cs", "ne", "eq", "vc", "vs", "pl", "mi", "ge", "lt", "gt", "le")


@dataclass
class EA:
    mode: str
    reg: int = 0
    disp: int = 0
    xreg: int = 0
    xareg: bool = False
    xlong: bool = False
    value: int = 0

    def __str__(self):
        index = "%s%d.%s" % ("da"[self.xareg], self.xreg, "wl"[self.xlong])
        return {
            "dreg": "d%d" % self.reg,
            "areg": "a%d" % self.reg,
            "ind": "(a%d)" % self.reg,
            "postinc": "(a%d)+" % self.reg,
            "predec": "-(a%d)" % self.reg,
            "disp": "%d(a%d)" % (self.disp, self.reg),
            "index": "%d(a%d,%s)" % (self.disp, self.reg, index),
            "pcindex": "$%06X(pc,%s)" % (self.value, index),
            "imm": "#$%X" % self.value,
        }.get(self.mode, "$%06X" % (self.value & 0xFFFFFF))


@dataclass
class Insn:
    addr: int
    length: int
    op: str
    size: int
    src: EA | None
    dst: EA | None
    cond: int | None
    target: int | None
    flow: str
    extra: dict

    def __str__(self):
        condition = "" if self.cond is None else " " + CC_NAMES[self.cond]
        registers = ["d%d" % n if n < 8 else "a%d" % (n - 8) for n in self.extra.get("regs", [])]
        target = [] if self.target is None else ["$%06X" % self.target]
        operands = [*map(str, filter(None, (self.src, self.dst))), *registers, *target]
        size = {1: ".b", 2: ".w", 4: ".l"}.get(self.size, "")
        return "%s%s%s %s" % (self.op, size, condition, ",".join(operands))


@functools.cache
def translator(rom_path, _process):
    return subprocess.Popen([TRANSLATOR, "decode", rom_path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)


@functools.cache
def decode(addr):
    # A forked worker must not share its parent's pipe.
    pipe = translator(ROOT / "rom/ristar.md", os.getpid())
    print(addr, file=pipe.stdin, flush=True)
    *fields, to_mem, to_usp, regs = json.loads(pipe.stdout.readline())
    extra = {"to_mem": to_mem, "to_usp": to_usp, "regs": regs}
    fields[4:6] = [operand and EA(*operand) for operand in fields[4:6]]
    return Insn(*fields, {name: value for name, value in extra.items() if value is not None})
