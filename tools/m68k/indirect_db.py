"""The reasoned half of the indirect-target database: db/indirect_sites.txt.

db/indirect.txt keeps its three-field edge lines (`kind from to`), which say
only that a transfer happened.  This sidecar says why a target set is what it
is.  Every line is `RECORD FIELD... [-- free text]`; `#` starts a comment.

  table SITE KIND BASE STRIDE COUNT BOUND [via@ADDR]
      A bounded table read from the image at analysis time.  KIND is `bra`
      (the slots themselves are the targets), `long` (32-bit addresses),
      `woff` (signed 16-bit offsets from BASE) or `uwoff` (unsigned).  BOUND
      is one of limit@ADDR (an instruction that limits the index),
      writers@ADDR,... (the closed set of instructions that write the index),
      next@ADDR (another table or known code starts at the table's end),
      invalid@ADDR (the slot at the table's end is not a valid entry) or
      bytes@TAB,STEP,LEN,SCALE (the index is a byte read from TAB+k*STEP,
      k < LEN, times SCALE; COUNT is the largest such offset / STRIDE + 1),
      ctl@SLOT (the last slot is a single rts or jmp: the table ends inside
      or after it), inline@SLOT (the last slot is the start of in-function
      code that follows the branch slots) or sibling@OTHER (the table reads
      the same RAM index as OTHER's and is one slot longer than its branch
      run so that both allow the same largest index; the extra slot is code)
      or peer@ADDR (ADDR reads a byte table with the same RAM index, and that
      table holds COUNT bytes before analysed code).  limit and writers are proven;
      the others are structural (docs/notes/indirect_targets.md).
      via@ADDR names the instruction that reads the table when that is not
      the site itself (a RAM pointer loaded from a table and called later).
  list SITE BASE STRIDE COUNT term@END [via@ADDR]
      COUNT records of STRIDE bytes whose first long is the target, ended by
      a negative long at END that the reader tests before every call.
  walk SITE call|obj:+DISP interp@SITE ROOTS
      The targets of an object-script interpreter: every script reachable
      from ROOTS (M:TABLE:N master tables of N block offsets, B:BLOCK blocks
      of count+1 script offsets, S:START single scripts) is walked with the
      opcode lengths read from the handlers of the dispatch table at interp@;
      `call` collects the targets of the handler's `jsr (a2)`, obj:+DISP the
      routine addresses handlers store into (DISP,a0) (tools/m68k/objscript.py).
  range SITE START END irq@ADDR
      Every instruction start from START to END: ADDR stores a PC that an
      interrupt stacked while the code between START and END ran.
  field SITE closed|hand|open WHERE
      The site calls through a routine pointer; WHERE is abs:ADDRESS,
      obj:+DISP or arg:REG.  closed (abs: only) = the gate re-derives the
      writer set and every writer is a const line or a table read (via@) of
      this site; hand = closed by a hand-reviewed argument the gate cannot
      re-derive (arg:, obj:), counted apart; open = writers exist that store
      values the analysis cannot bound.
  const SITE TARGET writer@ADDR[+DISP],...
      A constant routine address stored into the site's pointer by ADDR: a
      `move.l #TARGET`, `pea TARGET` or `lea TARGET` (feeding the store), or
      with +DISP a `lea RECORD` whose long at RECORD+DISP is TARGET; a cited
      `adda #N` adds N to the value of the others.
  spec SITE TARGET RULE from@ADDR
      A speculative target: never observed, not proven, but decoded as a valid
      routine.  RULE names the inference and from@ the data or code that
      pointed at it.  The analysis makes it a function-table entry without
      making it a body boundary, so no other function's translation changes.
      RULE one-past-end: TARGET is the analysed instruction one slot past an
      inline (bra) table whose index nothing bounds, from@ the table base.
  open SITE WHY
      A site whose target set is known to be incomplete, with the reason.
  sibling SITE OTHER -- WHY
      SITE's table allows a smaller largest index than OTHER's, which reads
      the same RAM variable; WHY says why the larger values never reach SITE.
      A hand-reviewed argument: the gate checks that both read the same
      variable and counts the site apart (sibling_excused).
  beyond SITE VALUE TARGET|crash writer@ADDR,...|domain@VAR|sibling@OTHER
      An index VALUE past the site's table that SOURCE can produce (a
      constant writer of the index, the declared value domain of the index
      variable, or the reach of a sibling table on it).  TARGET: the address
      the original machine jumps to for VALUE, valid code, added to the
      site's targets; crash: decoding forward from that address, the
      original takes a fault whose handler hangs (illegal or line-A/F
      opcode, TRAP, address error) on the path it must take, so a working
      game never stores VALUE there.  The gate recomputes both.
  domain VAR LO-HI[,LO-HI] -- WHY
      The values the byte or word VAR can hold, where its writers are not
      constants (register stores from tables); every constant writer must
      lie inside.
  noise SITE TARGET WHY
      An edge in db/indirect.txt that is not a target of the site: TARGET
      must be an exception-vector routine (an interrupt taken right after the
      transfer is logged as its edge).
"""

import os

from .image import mask

FILE_NAME = "indirect_sites.txt"
TABLE_KINDS = ("bra", "long", "woff", "uwoff")
BOUND_KINDS = ("limit", "writers", "next", "invalid", "bytes", "ctl", "inline", "sibling", "peer")
PROVEN_BOUNDS = frozenset({"limit", "writers"})
FIELD_STATES = ("closed", "hand", "open")


class DbError(ValueError):
    pass


class TableRecord:
    __slots__ = ("site", "kind", "base", "stride", "count", "bound", "cited", "via", "line")

    def __init__(self, site, kind, base, stride, count, bound, cited, via, line):
        self.site = site
        self.kind = kind
        self.base = base
        self.stride = stride
        self.count = count
        self.bound = bound
        self.cited = cited
        self.via = via
        self.line = line

    def slots(self):
        return [self.base + index * self.stride for index in range(self.count)]

    def targets(self, image):
        found = []
        for slot in self.slots():
            if self.kind == "bra":
                found.append(slot)
            elif self.kind == "long":
                found.append(mask(image.read_long(slot)))
            else:
                word = image.read_word(slot)
                if self.kind == "woff" and word & 0x8000:
                    word -= 0x10000
                found.append(mask(self.base + word))
        return found


class SiteDb:
    def __init__(self):
        self.tables = {}
        self.fields = {}
        self.consts = {}
        self.specs = {}
        self.open = {}
        self.noise = {}
        self.lists = {}
        self.walks = {}
        self.ranges = {}
        self.siblings = {}
        self.beyonds = {}
        self.domains = {}
        self.notes = {}

    def all_sites(self):
        return sorted(
            set(self.tables) | set(self.fields) | set(self.consts)
            | set(self.specs) | set(self.open) | set(self.noise)
            | set(self.lists) | set(self.walks) | set(self.ranges)
        )

    def spec_targets(self):
        return sorted({target for items in self.specs.values() for target, _, _, _ in items})

    def is_open(self, site):
        field = self.fields.get(site)
        return site in self.open or (field is not None and field[0] == "open")

    def record_sites(self):
        return sorted(set(self.tables) | set(self.lists) | set(self.walks) | set(self.ranges))

    def reasoned_targets(self, site, image):
        """R: every target a reasoned record of the site gives."""
        from . import objscript
        targets = []
        for record in self.tables.get(site, ()):
            targets.extend(record.targets(image))
        for record in self.lists.get(site, ()):
            targets.extend(record.targets(image))
        for role, interp, roots, _ in self.walks.get(site, ()):
            targets.extend(objscript.walk(image, interp, roots).get(role, ()))
        for start, end, _, _ in self.ranges.get(site, ()):
            targets.extend(instruction_starts(image, start, end) or ())
        targets.extend(target for target, _, _ in self.consts.get(site, ()))
        targets.extend(target for _, target, _, _ in self.beyonds.get(site, ()) if target is not None)
        return sorted(set(targets))

    def describe(self, site):
        """(base, kind, stride, bound) of the site's first record, for the
        analysis's Table."""
        for record in self.tables.get(site, ()):
            return record.base, record.kind, record.stride, "%s@%06X" % (record.bound, record.cited[0])
        for record in self.lists.get(site, ()):
            return record.base, "long", record.stride, "term@%06X" % record.cited[0]
        for _, interp, _, _ in self.walks.get(site, ()):
            return interp, "walk", 1, "walk@%06X" % interp
        for start, _, _, _ in self.ranges.get(site, ()):
            return start, "range", 2, "irq@%06X" % start
        return site, "const", 4, "const"


def instruction_starts(image, start, end):
    """Every instruction start from START to END by linear decoding, or None
    when the decoding does not land on END."""
    from .decode import decode
    found = []
    addr = start
    while addr <= end:
        insn = decode(image.flat, addr)
        if insn.flow == "illegal" or insn.length <= 0:
            return None
        found.append(addr)
        addr += insn.length
    return found if found and found[-1] == end else None


class ListRecord:
    __slots__ = ("site", "base", "stride", "count", "cited", "via", "line")

    def __init__(self, site, base, stride, count, cited, via, line):
        self.site = site
        self.base = base
        self.stride = stride
        self.count = count
        self.cited = cited
        self.via = via
        self.line = line

    def targets(self, image):
        return [mask(image.read_long(self.base + index * self.stride)) for index in range(self.count)]


def _address(text, path, number):
    try:
        value = int(text, 16)
    except ValueError:
        raise DbError("%s:%d: invalid address %r" % (path, number, text))
    return mask(value)


def _cited(text, prefix, path, number):
    if not text.startswith(prefix + "@"):
        raise DbError("%s:%d: expected %s@ADDR, got %r" % (path, number, prefix, text))
    return [_address(part, path, number) for part in text[len(prefix) + 1:].split(",")]


def _writers(text, path, number):
    if not text.startswith("writer@"):
        raise DbError("%s:%d: expected writer@ADDR, got %r" % (path, number, text))
    found = []
    for part in text[len("writer@"):].split(","):
        addr, _, disp = part.partition("+")
        found.append((_address(addr, path, number), int(disp, 16) if disp else None))
    return found


def _roots(text, path, number):
    roots = []
    for part in text.split(","):
        fields = part.split(":")
        if fields[0] == "M" and len(fields) == 3:
            roots.append(("M", _address(fields[1], path, number), int(fields[2])))
        elif fields[0] in ("B", "S") and len(fields) == 2:
            roots.append((fields[0], _address(fields[1], path, number), 0))
        else:
            raise DbError("%s:%d: walk root %r is not M:TABLE:N, B:BLOCK or S:START" % (path, number, part))
    return tuple(roots)


def parse(text, path=FILE_NAME):
    db = SiteDb()
    for number, raw in enumerate(text.splitlines(), 1):
        line = raw.split("#", 1)[0]
        note = ""
        if " -- " in line:
            line, note = line.split(" -- ", 1)
        fields = line.split()
        if not fields:
            continue
        record = fields[0]
        if record == "table":
            if len(fields) not in (7, 8):
                raise DbError("%s:%d: table needs SITE KIND BASE STRIDE COUNT BOUND [via@ADDR]" % (path, number))
            site = _address(fields[1], path, number)
            kind = fields[2]
            if kind not in TABLE_KINDS:
                raise DbError("%s:%d: unknown table kind %r" % (path, number, kind))
            base = _address(fields[3], path, number)
            try:
                stride = int(fields[4])
                count = int(fields[5])
            except ValueError:
                raise DbError("%s:%d: STRIDE and COUNT are decimal" % (path, number))
            if stride not in (2, 4, 6, 8) or not 1 <= count <= 4096:
                raise DbError("%s:%d: implausible stride or count" % (path, number))
            bound_kind = fields[6].split("@", 1)[0]
            if bound_kind not in BOUND_KINDS:
                raise DbError("%s:%d: bound needs a reason (%s)" % (path, number, ", ".join(BOUND_KINDS)))
            cited = _cited(fields[6], bound_kind, path, number)
            via = _cited(fields[7], "via", path, number)[0] if len(fields) == 8 else None
            db.tables.setdefault(site, []).append(
                TableRecord(site, kind, base, stride, count, bound_kind, cited, via, number)
            )
        elif record == "list":
            if len(fields) not in (6, 7):
                raise DbError("%s:%d: list needs SITE BASE STRIDE COUNT term@END [via@ADDR]" % (path, number))
            site = _address(fields[1], path, number)
            try:
                stride = int(fields[3])
                count = int(fields[4])
            except ValueError:
                raise DbError("%s:%d: STRIDE and COUNT are decimal" % (path, number))
            cited = _cited(fields[5], "term", path, number)
            via = _cited(fields[6], "via", path, number)[0] if len(fields) == 7 else None
            db.lists.setdefault(site, []).append(
                ListRecord(site, _address(fields[2], path, number), stride, count, cited, via, number))
        elif record == "walk":
            if len(fields) != 5 or not (fields[2] == "call" or fields[2].startswith("obj:+")):
                raise DbError("%s:%d: walk needs SITE call|obj:+DISP interp@SITE ROOTS" % (path, number))
            interp = _cited(fields[3], "interp", path, number)[0]
            db.walks.setdefault(_address(fields[1], path, number), []).append(
                (fields[2], interp, _roots(fields[4], path, number), number))
        elif record == "range":
            if len(fields) != 5:
                raise DbError("%s:%d: range needs SITE START END irq@ADDR" % (path, number))
            db.ranges.setdefault(_address(fields[1], path, number), []).append((
                _address(fields[2], path, number), _address(fields[3], path, number),
                _cited(fields[4], "irq", path, number)[0], number))
        elif record == "field":
            if len(fields) != 4 or fields[2] not in FIELD_STATES:
                raise DbError("%s:%d: field needs SITE closed|hand|open WHERE" % (path, number))
            db.fields[_address(fields[1], path, number)] = (fields[2], fields[3], number)
        elif record == "const":
            if len(fields) != 4:
                raise DbError("%s:%d: const needs SITE TARGET writer@ADDR" % (path, number))
            site = _address(fields[1], path, number)
            target = _address(fields[2], path, number)
            writers = _writers(fields[3], path, number)
            db.consts.setdefault(site, []).append((target, writers, number))
        elif record == "spec":
            if len(fields) != 5:
                raise DbError("%s:%d: spec needs SITE TARGET RULE from@ADDR" % (path, number))
            site = None if fields[1] == "-" else _address(fields[1], path, number)
            target = _address(fields[2], path, number)
            origin = _cited(fields[4], "from", path, number)
            db.specs.setdefault(site, []).append((target, fields[3], origin, number))
        elif record == "open":
            if len(fields) < 3:
                raise DbError("%s:%d: open needs SITE WHY" % (path, number))
            db.open[_address(fields[1], path, number)] = (" ".join(fields[2:]), number)
        elif record == "sibling":
            if len(fields) != 3 or not note.strip():
                raise DbError("%s:%d: sibling needs SITE OTHER -- WHY" % (path, number))
            db.siblings[_address(fields[1], path, number)] = (_address(fields[2], path, number), number)
        elif record == "beyond":
            if len(fields) != 5:
                raise DbError("%s:%d: beyond needs SITE VALUE TARGET|crash writer@ADDR,...|domain@VAR|sibling@OTHER" % (path, number))
            site = _address(fields[1], path, number)
            try:
                value = int(fields[2], 16)
            except ValueError:
                raise DbError("%s:%d: VALUE is hex" % (path, number))
            target = None if fields[3] == "crash" else _address(fields[3], path, number)
            source_kind = fields[4].split("@", 1)[0]
            if source_kind not in ("writer", "domain", "sibling"):
                raise DbError("%s:%d: beyond source is writer@, domain@ or sibling@" % (path, number))
            source = (source_kind, tuple(_cited(fields[4], source_kind, path, number)))
            db.beyonds.setdefault(site, []).append((value, target, source, number))
        elif record == "domain":
            if len(fields) != 3 or not note.strip():
                raise DbError("%s:%d: domain needs VAR LO-HI[,LO-HI] -- WHY" % (path, number))
            values = set()
            for part in fields[2].split(","):
                low, _, high = part.partition("-")
                try:
                    values.update(range(int(low, 16), int(high or low, 16) + 1))
                except ValueError:
                    raise DbError("%s:%d: domain ranges are hex LO-HI" % (path, number))
            db.domains[_address(fields[1], path, number)] = (frozenset(values), number)
        elif record == "noise":
            if len(fields) < 3 or (len(fields) == 3 and not note.strip()):
                raise DbError("%s:%d: noise needs SITE TARGET WHY" % (path, number))
            db.noise.setdefault(_address(fields[1], path, number), {})[_address(fields[2], path, number)] = number
        else:
            raise DbError("%s:%d: unknown record %r" % (path, number, record))
        if note:
            db.notes[number] = note.strip()
    return db


def read(db_dir):
    if db_dir is None:
        return SiteDb()
    path = os.path.join(db_dir, FILE_NAME)
    try:
        with open(path, "r", encoding="utf-8") as handle:
            text = handle.read()
    except FileNotFoundError:
        return SiteDb()
    return parse(text, path)
