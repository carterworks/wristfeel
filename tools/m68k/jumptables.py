"""Static recovery of the tables behind indirect jumps and calls.

A 68000 has no PC-relative long branch, so games dispatch through tables that
live in ROM.  Three shapes cover the whole game:

  a. a table of 16-bit offsets relative to the table address,
  b. a table of short branch instructions (`bra.s`/`bra.w`/`rts`),
  c. a table of 32-bit code addresses.

The index always comes from RAM, so nothing in the instruction stream says how
long a table is.  This module walks a table entry by entry and stops at the
first entry that cannot be one.  Stopping early loses code, stopping late
invents it: every rule below fails closed, and the analysis reports any target
the reference runs observed outside a recovered table as a failure.
"""

_BARRIERS = frozenset(
    {"jump", "ret", "rte", "trap", "stop", "illegal", "call", "callind"}
)
_ENTRY_FLOWS = frozenset({"jump", "cond", "ret", "rte"})
_MAX_ENTRIES = 4096
_MAX_STRAIGHT_RUN = 64
_ENTRY_STRIDES = (4, 2, 6)


class Table:
    __slots__ = ("site", "base", "kind", "idiom", "stride", "targets", "bound")

    def __init__(self, site, base, kind, idiom, stride, targets, bound):
        self.site = site
        self.base = base
        self.kind = kind
        self.idiom = idiom
        self.stride = stride
        self.targets = targets
        self.bound = bound

    def to_json(self):
        return {
            "site": self.site,
            "base": self.base,
            "kind": self.kind,
            "idiom": self.idiom,
            "stride": self.stride,
            "targets": self.targets,
            "bound": self.bound,
        }


class _Checker:
    """Whether a recovered address can be a code entry, cached per address."""

    def __init__(self, analysis):
        self.analysis = analysis
        self.image = analysis.image
        self.targets = {}

    def plausible_target(self, addr):
        addr &= 0xFFFFFF
        cached = self.targets.get(addr)
        if cached is None:
            cached = self._check(addr)
            self.targets[addr] = cached
        return cached

    def _check(self, addr):
        if addr % 2 or not self.image.contains(addr):
            return False
        position = addr
        for _ in range(_MAX_STRAIGHT_RUN):
            if not self.image.contains(position):
                return False
            insn = self.analysis.insn_at(position)
            if insn.flow == "illegal":
                return False
            if insn.flow in ("jump", "ret", "rte", "jumpind", "trap", "stop"):
                return True
            position += insn.length
        # Far past any data run: long straight-line code is still code.
        return True

    def entry_problem(self, addr, length):
        code_map = self.analysis.code_map
        for offset in range(0, length, 2):
            if code_map[addr + offset] == 2:
                return True
        for offset in range(2, length, 2):
            if code_map[addr + offset] == 1:
                return True
        return False


def _signed_word(value):
    return value - 0x10000 if value & 0x8000 else value


def _is_dreg(operand, reg):
    return operand is not None and operand.mode == "dreg" and operand.reg == reg


def _writes_dreg(insn, reg):
    if _is_dreg(insn.dst, reg):
        return True
    if insn.op == "movem" and not insn.extra.get("to_mem"):
        return reg in insn.extra.get("regs", ())
    return False


def _writes_areg(insn, reg):
    dst = insn.dst
    return dst is not None and dst.mode == "areg" and dst.reg == reg


def _infer_scale(before, reg, end=None):
    """The multiplier the code applied to `reg` since it was last written.

    Returns (factor, known).  `known` is false when the walk reaches a barrier
    or the start of the list without learning how the register was produced;
    that is the signal to guess the entry stride from the table contents.
    """
    factor = 1
    scaled = False
    for insn in reversed(before if end is None else before[:end]):
        if insn.flow in _BARRIERS:
            return factor, False
        if insn.op == "add" and _is_dreg(insn.src, reg) and _is_dreg(insn.dst, reg):
            factor *= 2
            scaled = True
            continue
        if insn.op in ("lsl", "asl") and _is_dreg(insn.dst, reg):
            count = insn.src.value if insn.src is not None and insn.src.mode == "imm" else 0
            if 0 < count <= 4:
                factor *= 1 << count
                scaled = True
                continue
        if insn.op == "mulu" and _is_dreg(insn.dst, reg):
            count = insn.src.value if insn.src is not None and insn.src.mode == "imm" else 0
            if 1 < count <= 8:
                factor *= count
                scaled = True
                continue
        if _writes_dreg(insn, reg):
            return factor, scaled
    return factor, scaled


def _definition(before, mode, reg):
    for index in range(len(before) - 1, -1, -1):
        insn = before[index]
        if insn.flow in _BARRIERS:
            return None, None
        if mode == "areg" and _writes_areg(insn, reg):
            return index, insn
        if mode == "dreg" and _writes_dreg(insn, reg):
            return index, insn
    return None, None


def _compare_bound(before, reg):
    for insn in reversed(before):
        if insn.flow in _BARRIERS:
            return None
        if insn.op == "add" and _is_dreg(insn.src, reg) and _is_dreg(insn.dst, reg):
            continue
        if insn.op in ("lsl", "asl") and _is_dreg(insn.dst, reg):
            continue
        if insn.op == "cmpi" and _is_dreg(insn.dst, reg):
            if insn.src is not None and insn.src.mode == "imm":
                bound = insn.src.value + 1
                if 1 <= bound <= _MAX_ENTRIES:
                    return bound
        if _writes_dreg(insn, reg):
            return None
    return None


def _lea_base(analysis, before, end, reg):
    _, definition = _definition(before[:end], "areg", reg)
    if definition is None or definition.op != "lea":
        return None
    src = definition.src
    if src is None or src.mode not in ("pcdisp", "absw", "absl"):
        return None
    base = src.value & 0xFFFFFF
    return base if analysis.image.contains(base) else None


def _scan_branch_table(analysis, checker, base, stride, cap):
    if stride not in (2, 4, 6, 8):
        return [], "unsupported stride"
    targets = []
    limit = cap if cap else _MAX_ENTRIES
    position = base
    bound = "first entry that is not a %d-byte branch" % stride
    while len(targets) < limit:
        if not analysis.image.contains_range(position, stride):
            bound = "end of image"
            break
        if position not in analysis.instruction_starts and checker.entry_problem(
            position, stride
        ):
            bound = "known code"
            break
        problem = _entry_problem(analysis, checker, position, stride, False)
        if problem is not None:
            bound = problem
            break
        targets.append(position)
        position += stride
    if cap and len(targets) >= cap:
        bound = "compare bound"
    return targets, bound


def _entry_problem(analysis, checker, position, stride, relaxed):
    consumed = 0
    while consumed < stride:
        insn = analysis.insn_at(position + consumed)
        if insn.flow == "illegal":
            return "illegal inside entry"
        if insn.flow in _ENTRY_FLOWS:
            if insn.flow in ("jump", "cond"):
                if not checker.plausible_target(insn.target & 0xFFFFFF):
                    return "implausible branch target"
            if consumed + insn.length != stride:
                return "entry runs past its slot"
            return None
        if not relaxed:
            return "entry is not a branch"
        consumed += insn.length
        if consumed > stride:
            return "entry runs past its slot"
    return None


def _scan_offset_table(analysis, checker, base, signed, cap):
    targets = []
    limit = cap if cap else _MAX_ENTRIES
    position = base
    lowest = None
    bound = "first implausible offset"
    while len(targets) < limit:
        if lowest is not None and position >= lowest:
            bound = "lowest target"
            break
        if position in analysis.instruction_starts or checker.entry_problem(position, 2):
            bound = "known code"
            break
        word = analysis.image.read_word(position)
        if word is None:
            bound = "end of image"
            break
        offset = _signed_word(word) if signed else word
        target = (base + offset) & 0xFFFFFF
        if not checker.plausible_target(target):
            bound = "implausible target"
            break
        if checker.entry_problem(target, 2):
            bound = "target splits known code"
            break
        targets.append(target)
        lowest = target if lowest is None else min(lowest, target)
        position += 2
    if cap and len(targets) >= cap:
        bound = "compare bound"
    return targets, bound


def _scan_long_table(analysis, checker, base, cap):
    targets = []
    limit = cap if cap else _MAX_ENTRIES
    position = base
    bound = "first implausible address"
    while len(targets) < limit:
        if position in analysis.instruction_starts or checker.entry_problem(position, 4):
            bound = "known code"
            break
        value = analysis.image.read_long(position)
        if value is None:
            bound = "end of image"
            break
        target = value & 0xFFFFFF
        if not checker.plausible_target(target):
            bound = "implausible target"
            break
        if checker.entry_problem(target, 2):
            bound = "target splits known code"
            break
        targets.append(target)
        position += 4
    if cap and len(targets) >= cap:
        bound = "compare bound"
    return targets, bound


def _loaded_from_word_table(before, reg, base):
    _, definition = _definition(before, "dreg", reg)
    if definition is None or definition.op != "move" or definition.size != 2:
        return False
    src = definition.src
    return (
        src is not None
        and src.mode == "pcindex"
        and (src.value & 0xFFFFFF) == base
    )


def _trailing_target(analysis, checker, base, stride, targets):
    """Whether the code right after the table is also a dispatch target.

    A dispatcher whose index range is one wider than its stored entries falls
    through to the first instruction after the table (0xC9CD6 does this and
    lands on an embedded second dispatcher).  That address is only taken when
    it is already a code entry, so this can never invent a function, and only
    when the following slot is not another such entry, so the rule cannot walk
    through a run of code.
    """
    end = base + len(targets) * stride
    following = end + stride
    if not analysis.is_entry(end):
        return False
    if _entry_problem(analysis, checker, end, stride, True) is not None:
        return False
    if analysis.is_entry(following) and _entry_problem(
        analysis, checker, following, stride, True
    ) is None:
        return False
    return True


def _pcindex_table(analysis, checker, insn, before):
    src = insn.src
    base = src.value & 0xFFFFFF
    reg = src.xreg
    if src.xareg or not analysis.image.contains(base):
        return None, "d"
    if _loaded_from_word_table(before, reg, base):
        cap = _compare_bound(before, reg)
        targets, bound = _scan_offset_table(analysis, checker, base, False, cap)
        if targets:
            return Table(0, base, "offset", "a", 2, targets, bound), "a"
        return None, "e"
    scale, known = _infer_scale(before, reg)
    cap = _compare_bound(before, reg)
    candidates = [scale] if known and scale in (2, 4, 6, 8) else list(_ENTRY_STRIDES)
    for stride in candidates:
        targets, bound = _scan_branch_table(analysis, checker, base, stride, cap)
        if targets:
            if _trailing_target(analysis, checker, base, stride, targets):
                targets = targets + [base + len(targets) * stride]
                bound = "trailing code entry"
            return Table(0, base, "branch", "b", stride, targets, bound), "b"
    return None, "e"


def _register_table(analysis, checker, insn, before):
    src = insn.src
    if src.mode != "ind" or src.reg is None:
        return None, "d"
    reg = src.reg
    index, definition = _definition(before, "areg", reg)
    if definition is None:
        return None, "d"
    if definition.op == "movea":
        table = definition.src
        if table is None or table.mode != "index":
            return None, "d"
        base = _lea_base(analysis, before, index, table.reg)
        if base is None:
            return None, "d"
        cap = _compare_bound(before[:index], table.xreg)
        targets, bound = _scan_long_table(analysis, checker, base, cap)
        if targets:
            return Table(0, base, "long", "c", 4, targets, bound), "c"
        return None, "d"
    if definition.op == "adda":
        offset = definition.src
        if offset is None:
            return None, "d"
        if offset.mode == "index":
            base = _lea_base(analysis, before, index, offset.reg)
            if base is None:
                return None, "d"
            stride, _ = _infer_scale(before, offset.xreg, index)
            cap = _compare_bound(before[:index], offset.xreg)
            targets, bound = _scan_offset_table(analysis, checker, base, True, cap)
            if targets:
                return Table(0, base, "offset", "a", stride, targets, bound), "a"
            return None, "d"
        if offset.mode == "dreg":
            load_index, load = _definition(before[:index], "dreg", offset.reg)
            if (
                load is None
                or load.op != "move"
                or load.size != 2
                or load.src is None
                or load.src.mode != "index"
            ):
                return None, "e"
            base = _lea_base(analysis, before, load_index, load.src.reg)
            if base is None:
                return None, "e"
            stride, _ = _infer_scale(before, load.src.xreg, load_index)
            cap = _compare_bound(before[:load_index], load.src.xreg)
            targets, bound = _scan_offset_table(analysis, checker, base, False, cap)
            if targets:
                return Table(0, base, "offset", "a", stride, targets, bound), "a"
            return None, "e"
        return None, "e"
    return None, "d"


def _classify(analysis, checker, insn, before):
    src = insn.src
    if src is None:
        return None, "e"
    if src.mode == "pcindex":
        return _pcindex_table(analysis, checker, insn, before)
    if src.mode == "ind":
        return _register_table(analysis, checker, insn, before)
    return None, "e"


def _collect_sites(analysis):
    sites = {}
    for function in analysis.functions.values():
        addresses = sorted(function.insns)
        for index, addr in enumerate(addresses):
            insn = function.insns[addr]
            if insn.flow not in ("jumpind", "callind"):
                continue
            previous = sites.get(addr)
            if previous is None or index > len(previous[0]):
                before = [function.insns[position] for position in addresses[:index]]
                sites[addr] = (before, insn)
    return sites


def scan(analysis):
    """Recover every table whose base is static.

    Returns (tables, classes): tables maps a site address to a Table, classes
    maps every indirect site to its idiom letter (a, b, c, d or e).
    """
    checker = _Checker(analysis)
    tables = {}
    classes = {}
    for site, (before, insn) in sorted(_collect_sites(analysis).items()):
        table, code = _classify(analysis, checker, insn, before)
        classes[site] = code
        if table is not None:
            table.site = site
            tables[site] = table
    return tables, classes
