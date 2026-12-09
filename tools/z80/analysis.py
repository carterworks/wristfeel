"""Recursive-descent analysis of the Z80 driver image.

The analysis is the only place that decides what is code and what is data.  It
walks from the entries in db/z80/entries.txt, keeps a shadow call stack so a
`ret` resolves to the instruction after its `call`, and carries constant values
of HL, HL', IX, IY, BC and DE so memory-mapped accesses (the YM ports, the bank
register, the mailbox) are attributed to an address instead of "somewhere".

Everything the walk cannot resolve is listed, never guessed.
"""

from dataclasses import dataclass

from .decode import Unsupported, decode

CODE_END_DEFAULT = 0x02DC
MAILBOX_START = 0x1FEA
MAILBOX_END = 0x1FFF
YM_START = 0x4000
YM_END = 0x4003
BANK_REGISTER = 0x6000
PSG_PORT = 0x7F11

MAX_STATES = 200000

UNKNOWN = (None,) * 8


class AnalysisError(Exception):
    pass


@dataclass(frozen=True)
class Access:
    site: int
    kind: str
    addr: int | None
    cls: str
    text: str


@dataclass
class Analysis:
    image: bytes
    base: int
    entries: list
    code_end: int
    insns: dict
    accesses: list
    code_writes: list
    unresolved_writes: list
    ports: list
    indirect: list
    push_ret: list
    im_modes: set
    has_ei: bool
    has_di: bool
    calls: int
    returns: int
    states: int
    unreached: list

    @property
    def instructions(self):
        return len(self.insns)

    @property
    def code_bytes(self):
        return sum(insn.length for insn in self.insns.values())

    @property
    def data_bytes(self):
        return len(self.image) - self.code_end

    def accesses_of(self, cls):
        return [a for a in self.accesses if a.cls == cls]

    def report(self):
        lines = []
        lines.append("z80 analysis")
        lines.append("image: base=%04X size=%04X code=0000..%04X data=%04X..%04X"
                     % (self.base, len(self.image), self.code_end - 1,
                        self.code_end, len(self.image) - 1))
        lines.append("entries: " + ", ".join("%04X" % e for e in self.entries))
        lines.append("instructions: %d" % self.instructions)
        lines.append("code bytes: %d" % self.code_bytes)
        lines.append("data bytes: %d" % self.data_bytes)
        lines.append("unreached bytes inside the code range: %d"
                     % len(self.unreached))
        for addr in self.unreached:
            lines.append("  unreached %04X" % addr)
        lines.append("calls: %d" % self.calls)
        lines.append("returns: %d" % self.returns)
        lines.append("states walked: %d" % self.states)
        lines.append("interrupts: ei=%s di=%s im=%s"
                     % (self.has_ei, self.has_di,
                        ",".join(str(m) for m in sorted(self.im_modes)) or "none"))
        lines.append("")
        lines.append("indirect transfers:")
        if not self.indirect:
            lines.append("  none")
        for site, kind, target in self.indirect:
            if target is None:
                lines.append("  %04X %s unresolved" % (site, kind))
            else:
                lines.append("  %04X %s -> %04X" % (site, kind, target))
        lines.append("push+ret dispatchers:")
        if not self.push_ret:
            lines.append("  none")
        for site, target in self.push_ret:
            lines.append("  %04X push+ret -> %04X" % (site, target))
        lines.append("")
        lines.append("writes into the code range:")
        if not self.code_writes:
            lines.append("  none")
        for site, addr, text in self.code_writes:
            lines.append("  %04X writes %04X  %s" % (site, addr, text))
        lines.append("unresolved memory writes:")
        if not self.unresolved_writes:
            lines.append("  none")
        for site, text in self.unresolved_writes:
            lines.append("  %04X  %s" % (site, text))
        lines.append("")
        lines.append("port accesses (in/out): %d" % len(self.ports))
        for site, kind, port in self.ports:
            if port is None:
                lines.append("  %04X %s (c)" % (site, kind))
            else:
                lines.append("  %04X %s port %02X" % (site, kind, port))
        for cls, title in (
                ("bank", "bank register 0x6000"),
                ("ym", "YM 0x4000-0x4003"),
                ("psg", "PSG 0x7F11"),
                ("mailbox", "mailbox 0x1FEA-0x1FFF")):
            items = self.accesses_of(cls)
            lines.append("")
            lines.append("%s: %d" % (title, len(items)))
            for access in items:
                lines.append("  %04X %s %04X  %s"
                             % (access.site, access.kind, access.addr,
                                access.text))
        return "\n".join(lines) + "\n"


_INDEX = {"hl": 0, "hl2": 2, "ix": 4, "iy": 5, "bc": 6, "de": 7}


def _get(state, name):
    index = _INDEX[name]
    if name in ("hl", "hl2", "bc", "de"):
        return state[index]
    return state[index]


def _set(state, name, value):
    values = list(state)
    index = _INDEX[name]
    if name == "hl":
        values[0] = None if value is None else (value >> 8) & 0xFF
        values[1] = None if value is None else value & 0xFF
    elif name == "hl2":
        values[2] = None if value is None else (value >> 8) & 0xFF
        values[3] = None if value is None else value & 0xFF
    else:
        values[index] = value
    return tuple(values)


def _hl(state):
    h, l = state[0], state[1]
    return None if h is None or l is None else (h << 8) | l


def _pair_value(name, state):
    if name == "hl":
        return _hl(state)
    if name == "hl2":
        h, l = state[2], state[3]
        return None if h is None or l is None else (h << 8) | l
    return _get(state, name)


def _apply(insn, state):
    op = insn.op
    if op == "ld16":
        if insn.dst in ("hl", "ix", "iy", "bc", "de"):
            return _set(state, insn.dst, insn.imm)
        return state
    if op == "ld16_mem":
        if insn.dst in ("hl", "ix", "iy", "bc", "de"):
            return _set(state, insn.dst, None)
        return state
    if op == "ld":
        value = insn.imm if insn.src == "n" else None
        if insn.dst in ("h", "l"):
            if insn.dst == "h":
                return (value, state[1], state[2], state[3], state[4],
                        state[5], state[6], state[7])
            return (state[0], value, state[2], state[3], state[4], state[5],
                    state[6], state[7])
        if insn.dst in ("b", "c"):
            if value is None or state[6] is None:
                return _set(state, "bc", None)
            if insn.dst == "b":
                return _set(state, "bc", (value << 8) | (state[6] & 0xFF))
            return _set(state, "bc", (state[6] & 0xFF00) | value)
        if insn.dst in ("d", "e"):
            if value is None or state[7] is None:
                return _set(state, "de", None)
            if insn.dst == "d":
                return _set(state, "de", (value << 8) | (state[7] & 0xFF))
            return _set(state, "de", (state[7] & 0xFF00) | value)
        return state
    if op == "pop":
        if insn.dst in ("hl", "ix", "iy", "bc", "de"):
            return _set(state, insn.dst, None)
        return state
    if op == "ex":
        if insn.dst == "(sp)":
            if insn.src == "hl":
                return _set(state, "hl", None)
            if insn.src == "ix":
                return _set(state, "ix", None)
            return _set(state, "iy", None)
        if insn.dst == "de":
            hl = _hl(state)
            de = _get(state, "de")
            state = _set(state, "hl", de)
            return _set(state, "de", hl)
        return state
    if op == "exx":
        return (state[2], state[3], state[0], state[1], state[4], state[5],
                None, None)
    if op in ("inc16", "dec16"):
        if insn.dst not in ("hl", "ix", "iy", "bc", "de"):
            return state
        value = _pair_value(insn.dst, state)
        value = None if value is None else (value + (1 if op == "inc16" else -1)) & 0xFFFF
        return _set(state, insn.dst, value)
    if op == "add16":
        if insn.dst not in ("hl", "ix", "iy"):
            return state
        dst = _pair_value(insn.dst, state)
        src = _pair_value(insn.src, state)
        value = None if dst is None or src is None else (dst + src) & 0xFFFF
        return _set(state, insn.dst, value)
    if op == "block":
        if insn.dst in ("ldi", "ldd", "ldir", "lddr"):
            hl = _pair_value("hl", state)
            de = _get(state, "de")
            bc = _get(state, "bc")
            delta = insn.disp
            state = _set(state, "hl", None if hl is None else
                         (hl + delta) & 0xFFFF)
            state = _set(state, "de", None if de is None else
                         (de + delta) & 0xFFFF)
            state = _set(state, "bc", None if bc is None else
                         (bc - 1) & 0xFFFF)
            return state
        if insn.dst in ("cpi", "cpd", "cpir", "cpdr", "ini", "ind", "inir",
                        "indr", "outi", "outd", "otir", "otdr"):
            hl = _pair_value("hl", state)
            delta = insn.disp
            state = _set(state, "hl", None if hl is None else
                         (hl + delta) & 0xFFFF)
            if insn.dst in ("cpi", "cpd", "cpir", "cpdr"):
                bc = _get(state, "bc")
                state = _set(state, "bc", None if bc is None else
                             (bc - 1) & 0xFFFF)
            else:
                state = _set(state, "bc", None)
            return state
    return state


def _operand_address(name, insn, state):
    if name == "(hl)":
        return _hl(state)
    if name == "(ix+d)":
        value = state[4]
        return None if value is None else (value + insn.disp) & 0xFFFF
    if name == "(iy+d)":
        value = state[5]
        return None if value is None else (value + insn.disp) & 0xFFFF
    if name == "(bc)":
        return _get(state, "bc")
    if name == "(de)":
        return _get(state, "de")
    if name == "(nn)":
        return insn.imm
    return None


def _classify(addr, code_end, size):
    if addr is None:
        return "unknown"
    if addr < code_end:
        return "code"
    if addr < size:
        return "data"
    if MAILBOX_START <= addr <= MAILBOX_END:
        return "mailbox"
    if YM_START <= addr <= YM_END:
        return "ym"
    if addr == BANK_REGISTER:
        return "bank"
    if addr == PSG_PORT:
        return "psg"
    if 0x8000 <= addr <= 0xFFFF:
        return "window"
    return "ram"


_MEMORY_NAMES = ("(hl)", "(ix+d)", "(iy+d)", "(bc)", "(de)", "(nn)")


def _memory_ops(insn):
    op = insn.op
    if op == "ld":
        ops = []
        if insn.dst in _MEMORY_NAMES:
            ops.append(("write", insn.dst))
        if insn.src in _MEMORY_NAMES:
            ops.append(("read", insn.src))
        return ops
    if op == "ld16_mem":
        return [("write" if insn.dst == "(nn)" else "read", "(nn)")]
    if op == "ld_mem_a":
        if insn.dst in ("(bc)", "(de)", "(nn)"):
            return [("write", insn.dst)]
        if insn.src in ("(bc)", "(de)", "(nn)"):
            return [("read", insn.src)]
        return []
    if op in ("inc", "dec"):
        if insn.dst in ("(hl)", "(ix+d)", "(iy+d)"):
            return [("read", insn.dst), ("write", insn.dst)]
        return []
    if op in ("add", "adc", "sub", "sbc", "and", "xor", "or", "cp"):
        if insn.src in ("(hl)", "(ix+d)", "(iy+d)"):
            return [("read", insn.src)]
        return []
    if op in ("rlc", "rrc", "rl", "rr", "sla", "sra", "srl", "res", "set"):
        if insn.dst in ("(hl)", "(ix+d)", "(iy+d)"):
            return [("read", insn.dst), ("write", insn.dst)]
        return []
    if op == "bit":
        if insn.dst in ("(hl)", "(ix+d)", "(iy+d)"):
            return [("read", insn.dst)]
        return []
    if op in ("rrd", "rld"):
        return [("read", "(hl)"), ("write", "(hl)")]
    if op == "block":
        name = insn.dst
        if name in ("ldi", "ldd", "ldir", "lddr"):
            return [("read", "(hl)"), ("write", "(de)")]
        if name in ("cpi", "cpd", "cpir", "cpdr"):
            return [("read", "(hl)")]
        if name in ("ini", "ind", "inir", "indr"):
            return [("write", "(hl)")]
        if name in ("outi", "outd", "otir", "otdr"):
            return [("read", "(hl)")]
        return []
    return []


def _block_expansion(insn, state):
    """Every byte a block instruction touches, when HL/DE/BC are known."""
    if insn.op != "block":
        return []
    name = insn.dst
    direction = insn.disp
    hl = _pair_value("hl", state)
    de = _get(state, "de")
    bc = _get(state, "bc")
    if bc is None or bc == 0 or bc > 256:
        return []
    ops = []
    for index in range(bc):
        offset = index * direction
        if name in ("ldi", "ldd", "ldir", "lddr"):
            if hl is not None:
                ops.append(("read", (hl + offset) & 0xFFFF))
            if de is not None:
                ops.append(("write", (de + offset) & 0xFFFF))
        elif name in ("cpi", "cpd", "cpir", "cpdr"):
            if hl is not None:
                ops.append(("read", (hl + offset) & 0xFFFF))
        elif name in ("ini", "ind", "inir", "indr"):
            if hl is not None:
                ops.append(("write", (hl + offset) & 0xFFFF))
        elif name in ("outi", "outd", "otir", "otdr"):
            if hl is not None:
                ops.append(("read", (hl + offset) & 0xFFFF))
    return ops


def analyze(image, base, entries, code_end=None):
    code_end = CODE_END_DEFAULT if code_end is None else code_end
    insns = {}
    accesses = set()
    code_writes = []
    unresolved_writes = []
    indirect = []
    im_modes = set()
    has_ei = False
    has_di = False
    calls = 0
    returns = 0
    call_sites = set()
    ret_sites = set()
    seen = set()
    state_count = 0

    def fetch(addr):
        if addr not in insns:
            try:
                insns[addr] = decode(image, addr, base)
            except Unsupported as error:
                raise AnalysisError(str(error))
            except Exception as error:
                raise AnalysisError("cannot decode %04X: %s" % (addr, error))
        return insns[addr]

    def record(insn, state):
        def add(kind, addr):
            cls = _classify(addr, code_end, len(image))
            accesses.add(Access(insn.addr, kind, addr, cls, insn.text))
            if kind == "write":
                if addr is None:
                    unresolved_writes.append((insn.addr, insn.text))
                elif addr < code_end:
                    code_writes.append((insn.addr, addr, insn.text))
        for kind, operand in _memory_ops(insn):
            add(kind, _operand_address(operand, insn, state))
        for kind, addr in _block_expansion(insn, state):
            add(kind, addr)

    def walk(addr, state, rets):
        nonlocal calls, returns, state_count, has_ei, has_di
        while True:
            key = (addr, state, rets)
            if key in seen:
                return
            seen.add(key)
            state_count += 1
            if state_count > MAX_STATES:
                raise AnalysisError(
                    "state explosion at %04X; the analysis would not terminate"
                    % addr)
            if addr >= len(image):
                indirect.append((addr, "jump-out", None))
                return
            insn = fetch(addr)
            record(insn, state)
            if insn.op == "ei":
                has_ei = True
            elif insn.op == "di":
                has_di = True
            elif insn.op == "im":
                im_modes.add(insn.imm)
            if insn.op == "call":
                call_sites.add(insn.addr)
                if insn.cond:
                    walk(insn.target, state, rets + (insn.next_addr,))
                    addr = insn.next_addr
                    continue
                rets = rets + (insn.next_addr,)
                addr = insn.target
                state = _apply(insn, state)
                continue
            if insn.op == "jp":
                if insn.dst in ("(hl)", "(ix)", "(iy)"):
                    value = _pair_value(insn.dst[1:-1], state)
                    if value is None:
                        indirect.append((insn.addr, "jp " + insn.dst, None))
                        return
                    indirect.append((insn.addr, "jp " + insn.dst, value))
                    addr = value
                    state = _apply(insn, state)
                    continue
                if insn.cond:
                    walk(insn.target, state, rets)
                    addr = insn.next_addr
                    state = _apply(insn, state)
                    continue
                addr = insn.target
                state = _apply(insn, state)
                continue
            if insn.op in ("jr", "djnz"):
                if insn.cond or insn.op == "djnz":
                    walk(insn.target, state, rets)
                    addr = insn.next_addr
                else:
                    addr = insn.target
                state = _apply(insn, state)
                continue
            if insn.op == "rst":
                call_sites.add(insn.addr)
                if insn.target >= len(image):
                    indirect.append((insn.addr, "rst", None))
                    return
                rets = rets + (insn.next_addr,)
                addr = insn.target
                state = _apply(insn, state)
                continue
            if insn.op in ("ret", "reti", "retn"):
                ret_sites.add(insn.addr)
                if insn.cond:
                    if rets:
                        walk(rets[-1], state, rets[:-1])
                    else:
                        indirect.append((insn.addr, "ret " + insn.cond, None))
                    addr = insn.next_addr
                    state = _apply(insn, state)
                    continue
                if not rets:
                    indirect.append((insn.addr, "ret", None))
                    return
                addr = rets[-1]
                rets = rets[:-1]
                state = _apply(insn, state)
                continue
            if insn.op == "halt":
                return
            state = _apply(insn, state)
            addr = insn.next_addr

    for entry in entries:
        walk(entry, UNKNOWN, ())

    calls = len(call_sites)
    returns = len(ret_sites)
    ports = _find_ports(insns)
    push_ret = _find_push_ret(insns)
    unreached = _unreached_bytes(insns, code_end)
    return Analysis(
        image=image, base=base, entries=list(entries), code_end=code_end,
        insns=insns,
        accesses=sorted(accesses, key=lambda a: (a.site, a.kind, a.addr or 0)),
        code_writes=sorted(set(code_writes)),
        unresolved_writes=sorted(set(unresolved_writes)), ports=ports,
        indirect=sorted(set(indirect)), push_ret=push_ret, im_modes=im_modes,
        has_ei=has_ei, has_di=has_di, calls=calls, returns=returns,
        states=state_count, unreached=unreached)


def _find_ports(insns):
    ports = []
    for addr in sorted(insns):
        insn = insns[addr]
        if insn.op == "in":
            ports.append((addr, "in", insn.imm if insn.src == "(n)" else None))
        elif insn.op == "out":
            ports.append((addr, "out", insn.imm if insn.dst == "(n)" else None))
    return ports


def _find_push_ret(insns):
    """Find `ld rr,nn; push rr; ret`, the Z80's computed-jump idiom."""
    found = []
    by_next = {}
    for insn in insns.values():
        by_next.setdefault(insn.next_addr, insn)
    for addr in sorted(insns):
        insn = insns[addr]
        if insn.op != "push":
            continue
        previous = by_next.get(addr)
        if previous is None or previous.op != "ld16" or \
                previous.dst != insn.dst:
            continue
        following = insns.get(insn.next_addr)
        if following is None or following.op not in ("ret", "reti", "retn"):
            continue
        found.append((insn.addr, previous.imm))
    return found


def _unreached_bytes(insns, code_end):
    covered = [False] * code_end
    for insn in insns.values():
        for offset in range(insn.length):
            pos = insn.addr + offset
            if pos < code_end:
                covered[pos] = True
    return [addr for addr in range(code_end) if not covered[addr]]
