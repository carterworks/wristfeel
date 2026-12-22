"""Which per-run loop counts a leaf's original can produce, from an abstract
execution of its instructions.

Every input register and every RAM byte is unknown; immediates and ROM are
known.  Each register is a value with a mask of known bits, each flag is 0, 1
or unknown.  A branch whose condition the known flags decide follows one
edge, any other branch follows both.  The harness counts, per run, how often
each loop's back edge is taken (zero, one, many) once the head ran; the
execution carries those classes in its state, so the classes the completed
paths reach are every class a run of the original can reach.  An instruction
this model does not know makes every register and flag unknown, which only
loses precision.

States at the same instruction with the same loop classes are kept apart up
to KEEP_APART of them and joined after that (a bit stays known when every
joined state knows it with the same value), so the execution ends.
"""

M32 = 0xFFFFFFFF
UNKNOWN = (0, 0)
KEEP_APART = 8
STEP_LIMIT = 200000
CLASS_NAMES = ("zero", "one", "many")

CONDITIONS = (
    lambda n, z, v, c: True, lambda n, z, v, c: False,
    lambda n, z, v, c: not c and not z, lambda n, z, v, c: bool(c or z),
    lambda n, z, v, c: not c, lambda n, z, v, c: bool(c),
    lambda n, z, v, c: not z, lambda n, z, v, c: bool(z),
    lambda n, z, v, c: not v, lambda n, z, v, c: bool(v),
    lambda n, z, v, c: not n, lambda n, z, v, c: bool(n),
    lambda n, z, v, c: n == v, lambda n, z, v, c: n != v,
    lambda n, z, v, c: not z and n == v, lambda n, z, v, c: bool(z or n != v),
)


# Instructions that write only their destination operand (and the address
# registers their operands step) and the condition codes.
CLOBBER_OPERANDS = frozenset({
    "rol", "ror", "roxl", "roxr", "addx", "subx", "negx", "abcd", "sbcd",
    "nbcd", "tas", "cmpm", "move_from_sr", "ori_ccr", "andi_ccr",
    "eori_ccr", "move_to_ccr", "chk",
})


class Fault(Exception):
    """The concrete run faults here; such a state is invalid and uncounted."""


class Unsupported(Exception):
    """An instruction whose effect on control flow this model cannot bound."""


def mask(bits):
    return (1 << bits) - 1


def known(value):
    return (value[1] & M32, value[0] & value[1] & M32)


def const(number):
    return (number & M32, M32)


def is_known(value, bits):
    return value[1] & mask(bits) == mask(bits)


def low(value, bits):
    return value[0] & mask(bits) if is_known(value, bits) else None


def merge(old, new, bits):
    keep = M32 & ~mask(bits)
    return ((old[0] & keep) | (new[0] & mask(bits)),
            (old[1] & keep) | (new[1] & mask(bits)))


def sign_extend(number, bits):
    number &= mask(bits)
    return number - (1 << bits) if number >> (bits - 1) else number


def extend_known(value, bits):
    """value's low `bits` sign-extended to 32 bits."""
    number = low(value, bits)
    if number is None:
        return UNKNOWN
    return const(sign_extend(number, bits))


def join(a, b):
    same = a[1] & b[1] & ~(a[0] ^ b[0]) & M32
    return (a[0] & same, same)


def covers(a, b):
    """a describes every concrete value b describes."""
    return a[1] & ~b[1] == 0 and (a[0] ^ b[0]) & a[1] == 0


def bit_and(a, b):
    zeros = (a[1] & ~a[0]) | (b[1] & ~b[0])
    both = a[1] & b[1]
    m = (both | zeros) & M32
    return (a[0] & b[0] & m, m)


def bit_or(a, b):
    ones = (a[1] & a[0]) | (b[1] & b[0])
    m = ((a[1] & b[1]) | ones) & M32
    return ((a[0] | b[0]) & m, m)


def bit_eor(a, b):
    m = a[1] & b[1]
    return ((a[0] ^ b[0]) & m, m)


def logic_flags(state, result, bits):
    number = low(result, bits)
    if number is None:
        top = bits - 1
        n = (result[0] >> top) & 1 if (result[1] >> top) & 1 else None
        z = 0 if result[0] & result[1] & mask(bits) else None
        state.flags = (state.flags[0], n, z, 0, 0)
    else:
        state.flags = (state.flags[0], (number >> (bits - 1)) & 1,
                       int(number == 0), 0, 0)


def arithmetic(source, destination, bits, subtract):
    """(result, (n, z, v, c)) of destination -/+ source, or unknowns."""
    s = low(source, bits)
    d = low(destination, bits)
    if s is None or d is None:
        return UNKNOWN, (None, None, None, None)
    if subtract:
        result = (d - s) & mask(bits)
        carry = int(d < s)
        overflow = (((s ^ d) & (result ^ d)) >> (bits - 1)) & 1
    else:
        result = (d + s) & mask(bits)
        carry = int(d + s > mask(bits))
        overflow = (((s ^ result) & (d ^ result)) >> (bits - 1)) & 1
    return const(result), ((result >> (bits - 1)) & 1, int(result == 0),
                           overflow, carry)


class State:
    __slots__ = ("pc", "regs", "flags", "counts", "entered")

    def __init__(self, pc, regs, flags, counts, entered):
        self.pc = pc
        self.regs = regs
        self.flags = flags
        self.counts = counts
        self.entered = entered

    def copy(self):
        return State(self.pc, list(self.regs), self.flags, self.counts,
                     self.entered)

    def key(self):
        return (self.pc, self.counts, self.entered)

    def body(self):
        return (tuple(self.regs), self.flags)


def join_bodies(a, b):
    regs = tuple(join(x, y) for x, y in zip(a[0], b[0]))
    flags = tuple(x if x == y else None for x, y in zip(a[1], b[1]))
    return regs, flags


def covers_body(a, b):
    return all(covers(x, y) for x, y in zip(a[0], b[0])) and all(
        x is None or x == y for x, y in zip(a[1], b[1]))


class Machine:
    def __init__(self, info, rom):
        self.info = info
        self.rom = rom

    def rom_bytes(self, address, size):
        address &= 0xFFFFFF
        if size > 1 and address & 1:
            raise Fault()
        if address >= 0x400000:
            return None
        number = 0
        for index in range(size):
            spot = address + index
            number = (number << 8) | (self.rom[spot] if spot < len(self.rom)
                                      else 0xFF)
        return number

    def step_size(self, operand, size):
        return 2 if size == 1 and operand.reg == 7 else size

    def address(self, state, operand, size, effects=True):
        regs = state.regs
        mode = operand.mode
        if mode in ("absw", "absl", "pcdisp"):
            return operand.value & M32
        if mode == "pcindex":
            index = self.index_value(state, operand)
            return None if index is None else (operand.value + index) & M32
        base = regs[8 + operand.reg]
        if mode == "ind":
            return low(base, 32)
        if mode == "postinc":
            where = low(base, 32)
            if effects and where is not None:
                regs[8 + operand.reg] = const(
                    where + self.step_size(operand, size))
            return where
        if mode == "predec":
            where = low(base, 32)
            if where is None:
                return None
            where = (where - self.step_size(operand, size)) & M32
            if effects:
                regs[8 + operand.reg] = const(where)
            return where
        if mode == "disp":
            where = low(base, 32)
            return None if where is None else (where + operand.disp) & M32
        if mode == "index":
            where = low(base, 32)
            index = self.index_value(state, operand)
            if where is None or index is None:
                return None
            return (where + operand.disp + index) & M32
        raise Unsupported("addressing mode %s" % mode)

    def index_value(self, state, operand):
        register = state.regs[(8 if operand.xareg else 0) + operand.xreg]
        if operand.xlong:
            return low(register, 32)
        number = low(register, 16)
        return None if number is None else sign_extend(number, 16)

    def read(self, state, operand, size):
        mode = operand.mode
        if mode == "dreg":
            return state.regs[operand.reg]
        if mode == "areg":
            return state.regs[8 + operand.reg]
        if mode == "imm":
            return const(operand.value)
        where = self.address(state, operand, size)
        if where is None:
            return UNKNOWN
        target = where & 0xFFFFFF
        if size > 1 and target & 1:
            raise Fault()
        if target >= 0xE00000:
            return UNKNOWN
        if target >= 0x400000:
            raise Fault()
        return const(self.rom_bytes(target, size))

    def write(self, state, operand, size, value):
        mode = operand.mode
        if mode == "dreg":
            state.regs[operand.reg] = merge(state.regs[operand.reg], value,
                                            size * 8)
            return
        if mode == "areg":
            state.regs[8 + operand.reg] = value
            return
        where = self.address(state, operand, size)
        if where is None:
            return
        target = where & 0xFFFFFF
        if size > 1 and target & 1:
            raise Fault()
        if target < 0xE00000:
            raise Fault()

    def modify(self, state, operand, size):
        """Read then write back the same operand: the address side effect
        happens once, as on the 68000."""
        if operand.mode in ("dreg", "areg"):
            return self.read(state, operand, size), operand
        where = self.address(state, operand, size)
        fixed = type(operand)("absl", value=where) if where is not None \
            else None
        if fixed is None:
            return UNKNOWN, None
        return self.read(state, fixed, size), fixed

    def havoc(self, state):
        state.regs = [UNKNOWN] * 16
        state.flags = (None,) * 5

    def execute(self, state, insn):
        """Run one non-branching instruction on state (in place)."""
        op = insn.op
        size = insn.size or 2
        bits = size * 8
        src = insn.src
        dst = insn.dst
        x, n, z, v, c = state.flags
        if op == "nop":
            return
        if op == "moveq":
            state.regs[dst.reg] = const(src.value)
            logic_flags(state, state.regs[dst.reg], 32)
            return
        if op == "move":
            value = self.read(state, src, size)
            self.write(state, dst, size, value)
            logic_flags(state, value, bits)
            return
        if op == "movea":
            value = self.read(state, src, size)
            state.regs[8 + dst.reg] = (extend_known(value, 16) if size == 2
                                       else value)
            return
        if op == "lea":
            where = self.address(state, src, 4, effects=False)
            state.regs[8 + dst.reg] = UNKNOWN if where is None \
                else const(where)
            return
        if op == "pea":
            self.address(state, src, 4, effects=False)
            sp = low(state.regs[15], 32)
            state.regs[15] = UNKNOWN if sp is None else const(sp - 4)
            return
        if op in ("adda", "suba", "cmpa") or (
                op in ("addq", "subq") and dst.mode == "areg"):
            value = self.read(state, src, size)
            if size == 2 and op != "addq" and op != "subq":
                value = extend_known(value, 16)
            target = state.regs[8 + dst.reg]
            subtract = op in ("suba", "cmpa", "subq")
            result, flags = arithmetic(value, target, 32, subtract)
            if op == "cmpa":
                state.flags = (x,) + flags
            else:
                state.regs[8 + dst.reg] = result
            return
        if op in ("add", "sub", "addi", "subi", "addq", "subq"):
            value = self.read(state, src, size)
            target, where = self.modify(state, dst, size)
            subtract = op in ("sub", "subi", "subq")
            result, flags = arithmetic(value, target, bits, subtract)
            if where is not None:
                self.write(state, where, size, result)
            state.flags = (flags[3],) + flags
            return
        if op in ("cmp", "cmpi"):
            value = self.read(state, src, size)
            target = self.read(state, dst, size)
            _result, flags = arithmetic(value, target, bits, True)
            state.flags = (x,) + flags
            return
        if op == "tst":
            operand = dst or src
            logic_flags(state, self.read(state, operand, size), bits)
            return
        if op in ("and", "andi", "or", "ori", "eor", "eori"):
            value = self.read(state, src, size)
            target, where = self.modify(state, dst, size)
            combine = {"and": bit_and, "andi": bit_and, "or": bit_or,
                       "ori": bit_or, "eor": bit_eor, "eori": bit_eor}[op]
            result = combine(value, target)
            if where is not None:
                self.write(state, where, size, result)
            logic_flags(state, result, bits)
            return
        if op == "not":
            target, where = self.modify(state, dst, size)
            result = ((~target[0]) & target[1] & M32, target[1])
            if where is not None:
                self.write(state, where, size, result)
            logic_flags(state, result, bits)
            return
        if op == "neg":
            target, where = self.modify(state, dst, size)
            result, flags = arithmetic(target, const(0), bits, True)
            if where is not None:
                self.write(state, where, size, result)
            state.flags = (flags[3],) + flags
            return
        if op == "clr":
            self.write(state, dst, size, const(0))
            state.flags = (x, 0, 1, 0, 0)
            return
        if op == "ext":
            register = state.regs[dst.reg]
            if size == 2:
                result = merge(register, extend_known(register, 8), 16)
            else:
                result = extend_known(register, 16)
            state.regs[dst.reg] = result
            logic_flags(state, result, bits)
            return
        if op == "swap":
            value, known_bits = state.regs[dst.reg]
            result = (((value << 16) | (value >> 16)) & M32,
                      ((known_bits << 16) | (known_bits >> 16)) & M32)
            state.regs[dst.reg] = result
            logic_flags(state, result, 32)
            return
        if op == "exg":
            first = (8 if src.mode == "areg" else 0) + src.reg
            second = (8 if dst.mode == "areg" else 0) + dst.reg
            state.regs[first], state.regs[second] = (state.regs[second],
                                                     state.regs[first])
            return
        if op in ("lsl", "lsr", "asl", "asr"):
            self.shift(state, insn)
            return
        if op in ("btst", "bset", "bclr", "bchg"):
            self.bit(state, insn)
            return
        if op in ("mulu", "muls"):
            value = self.read(state, src, 2)
            target = state.regs[dst.reg]
            a, b = low(value, 16), low(target, 16)
            if a is None or b is None:
                result = UNKNOWN
            elif op == "mulu":
                result = const(a * b)
            else:
                result = const(sign_extend(a, 16) * sign_extend(b, 16))
            state.regs[dst.reg] = result
            logic_flags(state, result, 32)
            return
        if op in ("divu", "divs"):
            self.read(state, src, 2)
            state.regs[dst.reg] = UNKNOWN
            state.flags = (x, None, None, None, None)
            return
        if op == "scc":
            outcomes = self.outcomes(state, insn.cond)
            result = const(0xFF if outcomes == {True} else 0) \
                if len(outcomes) == 1 else UNKNOWN
            self.write(state, dst, 1, result)
            return
        if op == "movem":
            self.movem(state, insn)
            return
        if op in CLOBBER_OPERANDS:
            self.clobber(state, insn)
            return
        self.havoc(state)

    def clobber(self, state, insn):
        """An instruction whose result is not modelled: its register
        operands, the address registers it steps, and the flags become
        unknown."""
        for operand in (insn.src, insn.dst):
            if operand is None:
                continue
            if operand.mode == "dreg" and operand is insn.dst:
                state.regs[operand.reg] = UNKNOWN
            elif operand.mode == "areg" and operand is insn.dst:
                state.regs[8 + operand.reg] = UNKNOWN
            elif operand.mode in ("postinc", "predec"):
                state.regs[8 + operand.reg] = UNKNOWN
        state.flags = (None,) * 5

    def shift(self, state, insn):
        op = insn.op
        size = insn.size or 2
        bits = size * 8
        x = state.flags[0]
        if insn.src is None:
            target, where = self.modify(state, insn.dst, size)
            count = 1
        else:
            target = state.regs[insn.dst.reg]
            where = insn.dst
            count = (insn.src.value if insn.src.mode == "imm"
                     else low(state.regs[insn.src.reg], 6))
            if count is not None:
                count &= 63
        if count is None:
            if where is not None:
                self.write(state, where, size, merge(target, UNKNOWN, bits))
            state.flags = (None,) * 5
            return
        value, known_bits = target[0] & mask(bits), target[1] & mask(bits)
        top = 1 << (bits - 1)
        carry = 0
        overflow = 0
        for _ in range(count):
            if op in ("lsl", "asl"):
                out = (value >> (bits - 1)) & 1, (known_bits >> (bits - 1)) & 1
                value = (value << 1) & mask(bits)
                known_bits = ((known_bits << 1) | 1) & mask(bits)
                if op == "asl":
                    if known_bits & top and out[1]:
                        if ((value & top) != 0) != bool(out[0]):
                            overflow = 1
                    elif overflow == 0:
                        overflow = None
            else:
                out = value & 1, known_bits & 1
                sign = (value & top, known_bits & top)
                value >>= 1
                known_bits >>= 1
                if op == "asr":
                    value |= sign[0]
                    known_bits |= sign[1]
                else:
                    known_bits |= top
            carry = out[0] if out[1] else None
        result = (value & known_bits, known_bits)
        if where is not None:
            self.write(state, where, size, result)
        number = low(result, bits)
        n = ((result[0] >> (bits - 1)) & 1
             if (result[1] >> (bits - 1)) & 1 else None)
        z = (int(number == 0) if number is not None
             else (0 if result[0] & result[1] else None))
        if count == 0:
            state.flags = (x, n, z, 0, 0)
        else:
            state.flags = (carry, n, z, overflow if op == "asl" else 0,
                           carry)

    def bit(self, state, insn):
        op = insn.op
        number = (insn.src.value if insn.src.mode == "imm"
                  else low(state.regs[insn.src.reg], 8))
        x, n, _z, v, c = state.flags
        if insn.dst.mode == "dreg":
            register = state.regs[insn.dst.reg]
            if number is None:
                state.flags = (x, n, None, v, c)
                if op != "btst":
                    state.regs[insn.dst.reg] = UNKNOWN
                return
            bit = 1 << (number & 31)
            z = (0 if register[0] & bit else 1) if register[1] & bit \
                else None
            state.flags = (x, n, z, v, c)
            if op == "bset":
                state.regs[insn.dst.reg] = (register[0] | bit,
                                            register[1] | bit)
            elif op == "bclr":
                state.regs[insn.dst.reg] = (register[0] & ~bit,
                                            register[1] | bit)
            elif op == "bchg":
                state.regs[insn.dst.reg] = (register[0] ^ bit
                                            if register[1] & bit
                                            else register[0], register[1])
            return
        value, where = self.modify(state, insn.dst, 1)
        if number is None:
            z = None
        else:
            bit = 1 << (number & 7)
            z = (0 if value[0] & bit else 1) if value[1] & bit else None
        state.flags = (x, n, z, v, c)
        if op != "btst" and where is not None:
            self.write(state, where, 1, UNKNOWN)

    def movem(self, state, insn):
        size = insn.size
        registers = insn.extra.get("regs", [])
        if insn.extra.get("to_mem"):
            operand = insn.dst
            if operand.mode == "predec":
                base = low(state.regs[8 + operand.reg], 32)
                state.regs[8 + operand.reg] = UNKNOWN if base is None \
                    else const(base - size * len(registers))
            else:
                self.address(state, operand, size, effects=False)
            return
        operand = insn.src
        base = self.address(state, operand, size, effects=False)
        for index, register in enumerate(registers):
            slot = register if isinstance(register, int) else \
                (8 if register[0] == "a" else 0) + int(register[1])
            value = UNKNOWN
            if base is not None:
                fixed = type(operand)("absl", value=base + index * size)
                value = self.read(state, fixed, size)
            state.regs[slot] = extend_known(value, 16) if size == 2 else value
        if operand.mode == "postinc":
            state.regs[8 + operand.reg] = UNKNOWN if base is None \
                else const(base + size * len(registers))

    def outcomes(self, state, cond):
        _x, n, z, v, c = state.flags
        results = set()
        for nn in ((0, 1) if n is None else (n,)):
            for zz in ((0, 1) if z is None else (z,)):
                for vv in ((0, 1) if v is None else (v,)):
                    for cc in ((0, 1) if c is None else (c,)):
                        results.add(bool(CONDITIONS[cond](nn, zz, vv, cc)))
        return results


def possible_divisor_zero(machine, state, insn):
    probe = state.copy()
    value = machine.read(probe, insn.src, 2)
    number = low(value, 16)
    if number is not None:
        return number == 0
    return not (value[0] & value[1] & 0xFFFF)


def shared_heads(info):
    """Heads with more than one back edge: a per-run count of one back edge
    says nothing about the other, so neither prover claims one there."""
    backs = {}
    for head, back in info.loops:
        backs.setdefault(head, []).append(back)
    return {head: sorted(found) for head, found in backs.items()
            if len(found) > 1}


def loop_classes(info, rom):
    """{head: frozenset of the per-run classes ("zero", "one", "many")
    reached by runs that run the head}, or (None, reason)."""
    successors = {}
    for source, target in info.edges:
        successors.setdefault(source, []).append(target)
    loop_of = {}
    for index, (head, back) in enumerate(info.loops):
        loop_of.setdefault((back, head), index)
    heads = {head: index for index, (head, _back) in enumerate(info.loops)}
    machine = Machine(info, rom)
    start = State(info.entry, [UNKNOWN] * 16, (None,) * 5,
                  (0,) * len(info.loops), (0,) * len(info.loops))
    if info.entry in heads:
        entered = list(start.entered)
        entered[heads[info.entry]] = 1
        start.entered = tuple(entered)
    table = {}
    work = [start]
    finals = set()
    steps = 0

    def push(state):
        key = state.key()
        body = state.body()
        entry = table.get(key)
        if entry is None:
            table[key] = [False, [body]]
            work.append(state)
            return
        if entry[0]:
            joined = join_bodies(entry[1][0], body)
            if joined == entry[1][0]:
                return
            entry[1][0] = joined
        else:
            if any(covers_body(old, body) for old in entry[1]):
                return
            if len(entry[1]) < KEEP_APART:
                entry[1].append(body)
                work.append(state)
                return
            joined = body
            for old in entry[1]:
                joined = join_bodies(joined, old)
            entry[0] = True
            entry[1] = [joined]
        state = State(state.pc, list(joined[0]), joined[1], state.counts,
                      state.entered)
        work.append(state)

    def go(state, target):
        nxt = state.copy()
        nxt.pc = target
        loop = loop_of.get((state.pc, target))
        if loop is not None:
            counts = list(nxt.counts)
            counts[loop] = min(2, counts[loop] + 1)
            nxt.counts = tuple(counts)
        if target in heads:
            entered = list(nxt.entered)
            entered[heads[target]] = 1
            nxt.entered = tuple(entered)
        push(nxt)

    while work:
        steps += 1
        if steps > STEP_LIMIT:
            return None, ("the abstract execution passed %d steps"
                          % STEP_LIMIT)
        state = work.pop()
        insn = info.insns.get(state.pc)
        if insn is None:
            return None, "%06X is not a decoded instruction" % state.pc
        outs = successors.get(state.pc, [])
        if insn.flow in ("call", "callind"):
            return None, "%06X calls" % state.pc
        try:
            if insn.op in ("divu", "divs") and possible_divisor_zero(
                    machine, state, insn):
                finals.add((state.counts, state.entered))
            if insn.op == "bcc" or insn.op == "dbcc":
                fall = (state.pc + insn.length) & 0xFFFFFF
                taken = insn.target & 0xFFFFFF
                if insn.op == "bcc":
                    for outcome in machine.outcomes(state, insn.cond):
                        target = taken if outcome else fall
                        if target in outs:
                            go(state, target)
                        else:
                            finals.add((state.counts, state.entered))
                    continue
                for outcome in machine.outcomes(state, insn.cond):
                    if outcome:
                        if fall in outs:
                            go(state, fall)
                        else:
                            finals.add((state.counts, state.entered))
                        continue
                    nxt = state.copy()
                    register = nxt.regs[insn.dst.reg]
                    counter = low(register, 16)
                    if counter is None:
                        nxt.regs[insn.dst.reg] = merge(register, UNKNOWN, 16)
                        branches = (True, False)
                    else:
                        counter = (counter - 1) & 0xFFFF
                        nxt.regs[insn.dst.reg] = merge(register,
                                                       const(counter), 16)
                        branches = (counter != 0xFFFF,)
                    for branch in branches:
                        target = taken if branch else fall
                        if target in outs:
                            go(nxt, target)
                        else:
                            finals.add((nxt.counts, nxt.entered))
                continue
            if insn.op == "bra":
                target = insn.target & 0xFFFFFF
                if target in outs:
                    go(state, target)
                else:
                    finals.add((state.counts, state.entered))
                continue
            if insn.flow != "next" and outs:
                return None, ("%06X: %s continues inside the function at %s; "
                              "a path through it is not followed, so no "
                              "count is claimed"
                              % (state.pc, insn.op,
                                 ",".join("%06X" % target
                                          for target in sorted(outs))))
            if not outs:
                finals.add((state.counts, state.entered))
                continue
            nxt = state.copy()
            machine.execute(nxt, insn)
        except Fault:
            continue
        except Unsupported as error:
            return None, "%06X: %s" % (state.pc, error)
        for target in outs:
            go(nxt, target)
    result = {}
    shared = shared_heads(info)
    for index, (head, _back) in enumerate(info.loops):
        if head in shared:
            continue
        seen = {CLASS_NAMES[counts[index]] for counts, entered in finals
                if entered[index]}
        if seen:
            result[head] = frozenset(seen)
    return result, None
