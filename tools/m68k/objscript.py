"""Static walk of the object-script bytecode run by the interpreter whose
dispatch is `jmp (TABLE,pc,d1.w)` on an opcode byte read through (a2)+.

Nothing about the bytecode is written down here: each opcode's length,
branch operands, call targets and stored routine pointers come from a
symbolic run of its handler.  The script pointer a2 is tracked as
OPCODE_ADDRESS + constant + the sum of signed words read from the script.
"""

from .decode import decode
from .image import mask

SCRIPT_REG = 2
MAX_HANDLER_STEPS = 64
MAX_SCRIPT_OPS = 20000


class Addr:
    __slots__ = ("const", "terms")

    def __init__(self, const, terms=()):
        self.const = const
        self.terms = terms

    def plus(self, const=0, terms=()):
        return Addr(self.const + const, self.terms + tuple(terms))

    def at(self, image, opcode_addr):
        value = opcode_addr + self.const
        for offset in self.terms:
            value += _signed_word(image, opcode_addr + offset)
        return mask(value)


class End:
    __slots__ = ("kind", "a2", "conds")

    def __init__(self, kind, a2, conds):
        self.kind = kind
        self.a2 = a2
        self.conds = conds


class Handler:
    def __init__(self):
        self.ends = []
        self.calls = []
        self.stores = []


def _signed_word(image, addr):
    word = image.read_word(addr)
    return word - 0x10000 if word & 0x8000 else word


def _is_a2(operand, mode):
    return operand is not None and operand.mode == mode and operand.reg == SCRIPT_REG


def _dreg(operand):
    return operand.reg if operand is not None and operand.mode == "dreg" else None


def run_handler(image, start, resume, call_sites):
    """Every way the handler at START can end, with the a2 it leaves, the
    `jsr (a2)` targets at CALL_SITES and the computed routine addresses it
    stores into object fields."""
    handler = Handler()
    stack = [(start, Addr(1), {}, (), [], 0)]
    while stack:
        addr, a2, regs, conds, saved, steps = stack.pop()
        pushed = None
        while True:
            steps += 1
            if steps > MAX_HANDLER_STEPS:
                handler.ends.append(End("unknown", a2, conds))
                break
            insn = decode(image.flat, addr)
            src, dst = insn.src, insn.dst
            nxt = addr + insn.length
            if insn.op == "pea" and src.mode in ("absw", "absl"):
                pushed = mask(src.value)
                addr = nxt
                continue
            if insn.flow == "ret":
                kind = "next" if pushed == resume else ("yield" if pushed is not None else "unknown")
                handler.ends.append(End(kind, a2, conds))
                break
            if insn.flow == "callind":
                if _is_a2(src, "ind") and addr in call_sites:
                    handler.calls.append((addr, a2, conds))
                regs = {}
                addr = nxt
                continue
            if insn.flow == "call":
                regs = {}
                addr = nxt
                continue
            if insn.flow == "jump":
                target = mask(insn.target)
                if target == resume:
                    handler.ends.append(End("next", a2, conds))
                    break
                addr = target
                continue
            if insn.flow == "cond":
                test = regs.get("test")
                taken = conds + ((test, insn.cond, True),) if test else conds
                fall = conds + ((test, insn.cond, False),) if test else conds
                stack.append((mask(insn.target), a2, dict(regs), taken, list(saved), steps))
                conds = fall
                addr = nxt
                continue
            if insn.flow not in ("next",):
                handler.ends.append(End("unknown", a2, conds))
                break
            regs.pop("test", None)
            if _is_a2(src, "postinc"):
                size = insn.size if insn.op != "movem" else insn.size * len(insn.extra.get("regs", ()))
                reg = _dreg(dst)
                if reg is not None and insn.size == 1:
                    regs[reg] = ("byte", a2.const) if not a2.terms else None
                elif reg is not None and insn.size == 2:
                    regs[reg] = ("sw", a2.const) if not a2.terms else None
                elif reg is not None:
                    regs[reg] = None
                a2 = a2.plus(size)
                if dst is not None and dst.mode == "disp" and dst.reg == 0 and dst.disp == 0x10:
                    handler.ends.append(End("unknown", a2, conds))
                    break
                addr = nxt
                continue
            if _is_a2(src, "ind") and _dreg(dst) is not None:
                regs[dst.reg] = ("sw", a2.const) if insn.size == 2 and not a2.terms else None
                addr = nxt
                continue
            if insn.op in ("adda", "addq", "add", "lea") and dst is not None and dst.mode == "areg" and dst.reg == SCRIPT_REG:
                if insn.op == "lea" and _is_a2(src, "disp"):
                    a2 = a2.plus(src.disp)
                elif insn.op == "lea" and _is_a2(src, "ind"):
                    pass
                elif src.mode in ("imm", "quick"):
                    a2 = a2.plus(src.value)
                elif _dreg(src) is not None and regs.get(src.reg) and regs[src.reg][0] == "sw":
                    a2 = a2.plus(0, (regs[src.reg][1],))
                else:
                    handler.ends.append(End("unknown", a2, conds))
                    break
                addr = nxt
                continue
            if insn.op == "move" and insn.size == 4 and src.mode == "areg" and src.reg == SCRIPT_REG and dst.mode == "predec" and dst.reg == 7:
                saved.append(a2)
                addr = nxt
                continue
            if insn.op == "movea" and insn.size == 4 and src.mode == "postinc" and src.reg == 7 and dst.reg == SCRIPT_REG:
                if not saved:
                    handler.ends.append(End("unknown", a2, conds))
                    break
                a2 = saved.pop()
                addr = nxt
                continue
            if insn.op == "add" and insn.size == 4 and src.mode == "areg" and src.reg == SCRIPT_REG and _dreg(dst) is not None:
                value = regs.get(dst.reg)
                regs[dst.reg] = ("addr", a2.plus(0, (value[1],))) if value and value[0] == "sw" else None
                addr = nxt
                continue
            if insn.op == "ext" and _dreg(dst) is not None:
                addr = nxt
                continue
            if insn.op == "tst" and _dreg(dst) is not None:
                value = regs.get(dst.reg)
                regs["test"] = value if value and value[0] == "byte" and insn.size == 1 else None
                addr = nxt
                continue
            if insn.op == "move" and insn.size == 4 and _dreg(src) is not None and dst.mode == "disp" and dst.reg == 0:
                value = regs.get(src.reg)
                if value and value[0] == "addr":
                    handler.stores.append((dst.disp, value[1], conds))
                addr = nxt
                continue
            if dst is not None and dst.mode == "areg" and dst.reg == SCRIPT_REG:
                handler.ends.append(End("unknown", a2, conds))
                break
            if dst is not None and dst.mode == "disp" and dst.reg == 0 and dst.disp == 0x10:
                handler.ends.append(End("unknown", a2, conds))
                break
            reg = _dreg(dst)
            if reg is not None and insn.op not in ("cmp", "cmpi", "tst", "btst"):
                regs[reg] = None
            addr = nxt
    return handler


def _holds(image, opcode_addr, conds):
    for test, cond, taken in conds:
        if test is None:
            continue
        negative = image.read(opcode_addr + test[1], 1) & 0x80 != 0
        if cond == 11:
            truth = negative
        elif cond == 10:
            truth = not negative
        else:
            continue
        if truth != taken:
            return False
    return True


def interpreter(image, site):
    """The dispatch table of the `jmp (TABLE,pc,d1.w)` at SITE and the
    handler of every 4-byte `bra` slot."""
    insn = decode(image.flat, site)
    base = mask(insn.src.value)
    resume = site + insn.length
    handlers = []
    slot = base
    while True:
        branch = decode(image.flat, slot)
        if branch.op != "bra" or branch.length != 4:
            break
        handlers.append(mask(branch.target))
        slot += 4
    return base, resume, handlers


_CACHE = {}


def walk(image, site, roots):
    """{'call': targets of `jsr (a2)` in the handlers, 'obj:+DISP': routine
    addresses stored into (DISP,a0)} over every script reachable from ROOTS."""
    key = (id(image), site, roots)
    if key in _CACHE:
        return _CACHE[key]
    base, resume, handlers = interpreter(image, site)
    call_sites = set()
    for start in handlers:
        addr = start
        for _ in range(MAX_HANDLER_STEPS):
            insn = decode(image.flat, addr)
            if insn.flow == "callind" and _is_a2(insn.src, "ind"):
                call_sites.add(addr)
            if insn.flow in ("ret", "jump"):
                break
            addr += insn.length
    runs = [run_handler(image, start, resume, call_sites) for start in handlers]
    found = {"call": set()}
    starts = []
    for kind, table, count in roots:
        if kind == "M":
            for index in range(count):
                starts.extend(_block(image, mask(table + _signed_word(image, table + 2 * index))))
        elif kind == "B":
            starts.extend(_block(image, table))
        else:
            starts.append(table)
    seen = set()
    stack = list(starts)
    while stack and len(seen) < MAX_SCRIPT_OPS:
        addr = stack.pop()
        if addr in seen or not image.contains(addr):
            continue
        seen.add(addr)
        opcode = image.read(addr, 1)
        if opcode & 0x80 or opcode % 4 or opcode // 4 >= len(runs):
            continue
        run = runs[opcode // 4]
        for _, a2, conds in run.calls:
            if _holds(image, addr, conds):
                found["call"].add(a2.at(image, addr))
        for disp, value, conds in run.stores:
            if _holds(image, addr, conds):
                found.setdefault("obj:+%02X" % disp, set()).add(value.at(image, addr))
        for end in run.ends:
            if end.kind == "next" and _holds(image, addr, end.conds):
                stack.append(end.a2.at(image, addr))
    result = {role: sorted(targets) for role, targets in found.items()}
    result["scripts"] = len(starts)
    result["ops"] = len(seen)
    _CACHE[key] = result
    return result


def _block(image, block):
    count = image.read_word(block)
    return [mask(block + image.read_word(block + 2 + 2 * index)) for index in range(count + 1)]
