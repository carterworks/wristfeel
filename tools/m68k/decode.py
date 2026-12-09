from dataclasses import dataclass, field


@dataclass
class EA:
    mode: str
    reg: int = 0
    disp: int = 0
    xreg: int = 0
    xareg: bool = False
    xlong: bool = False
    value: int = 0


@dataclass
class Insn:
    addr: int
    length: int
    op: str
    size: int = 0
    src: EA | None = None
    dst: EA | None = None
    cond: int | None = None
    target: int | None = None
    flow: str = 'next'
    extra: dict = field(default_factory=dict)
    words: tuple = ()


CC_NAMES = ('t', 'f', 'hi', 'ls', 'cc', 'cs', 'ne', 'eq',
            'vc', 'vs', 'pl', 'mi', 'ge', 'lt', 'gt', 'le')

_DATA_ALTERABLE = frozenset({
    'dreg', 'ind', 'postinc', 'predec', 'disp', 'index', 'absw', 'absl',
})
_MEMORY_ALTERABLE = frozenset({
    'ind', 'postinc', 'predec', 'disp', 'index', 'absw', 'absl',
})
_CONTROL = frozenset({
    'ind', 'disp', 'index', 'absw', 'absl', 'pcdisp', 'pcindex',
})
_ALL = _DATA_ALTERABLE | frozenset({'areg', 'pcdisp', 'pcindex', 'imm'})
_ALL_BUT_AREG = _ALL - frozenset({'areg'})
_MOVEM_TO_MEMORY = frozenset({
    'ind', 'predec', 'disp', 'index', 'absw', 'absl',
})
_MOVEM_FROM_MEMORY = _CONTROL | frozenset({'postinc'})

_SIZE_BY_FIELD = (1, 2, 4)


class _Bad(Exception):
    pass


class _Short(Exception):
    pass


class _Reader:
    def __init__(self, rom, addr):
        self.rom = rom
        self.pos = addr
        self.words = []

    def word(self):
        pos = self.pos
        if pos < 0 or pos + 2 > len(self.rom):
            raise _Short
        value = (self.rom[pos] << 8) | self.rom[pos + 1]
        self.words.append(value)
        self.pos = pos + 2
        return value

    def long(self):
        high = self.word()
        low = self.word()
        return (high << 16) | low


def _signed(value, bits):
    sign = 1 << (bits - 1)
    return (value & (sign - 1)) - sign if value & sign else value


def _mode_name(mode, reg):
    if mode == 7:
        return ('absw', 'absl', 'pcdisp', 'pcindex', 'imm', None, None, None)[reg]
    return ('dreg', 'areg', 'ind', 'postinc', 'predec', 'disp', 'index')[mode]


def _allowed(mode, reg, allowed):
    name = _mode_name(mode, reg)
    return name is not None and name in allowed


def _read_ea(reader, mode, reg, size):
    name = _mode_name(mode, reg)
    if name is None:
        raise _Bad
    if name == 'dreg' or name == 'areg':
        return EA(name, reg=reg)
    if name == 'ind' or name == 'postinc' or name == 'predec':
        return EA(name, reg=reg)
    if name == 'disp':
        return EA('disp', reg=reg, disp=_signed(reader.word(), 16))
    if name == 'index':
        extension = reader.word()
        return EA(
            'index',
            reg=reg,
            disp=_signed(extension & 0xFF, 8),
            xreg=(extension >> 12) & 7,
            xareg=bool(extension & 0x8000),
            xlong=bool(extension & 0x0800),
        )
    if name == 'absw':
        value = _signed(reader.word(), 16)
        return EA('absw', value=value & 0xFFFFFFFF)
    if name == 'absl':
        return EA('absl', value=reader.long())
    if name == 'pcdisp':
        extension_addr = reader.pos
        displacement = _signed(reader.word(), 16)
        return EA(
            'pcdisp',
            disp=displacement,
            value=(extension_addr + displacement) & 0xFFFFFFFF,
        )
    if name == 'pcindex':
        extension_addr = reader.pos
        extension = reader.word()
        displacement = _signed(extension & 0xFF, 8)
        return EA(
            'pcindex',
            disp=displacement,
            value=(extension_addr + displacement) & 0xFFFFFFFF,
            xreg=(extension >> 12) & 7,
            xareg=bool(extension & 0x8000),
            xlong=bool(extension & 0x0800),
        )
    if size == 1:
        return EA('imm', value=reader.word() & 0xFF)
    if size == 2:
        return EA('imm', value=reader.word())
    if size == 4:
        return EA('imm', value=reader.long())
    raise _Bad


def _read_immediate(reader, size):
    if size == 1:
        return reader.word() & 0xFF
    if size == 2:
        return reader.word()
    if size == 4:
        return reader.long()
    raise _Bad


def _insn(addr, word, reader, op, **kwargs):
    return Insn(
        addr=addr,
        length=2 + 2 * len(reader.words),
        op=op,
        words=(word,) + tuple(reader.words),
        **kwargs,
    )


def _illegal(addr, word):
    return Insn(addr=addr, length=2, op='illegal', flow='illegal', words=(word,))


def _ea_operand(addr, word, reader, op, mode, reg, size, allowed, **kwargs):
    if not _allowed(mode, reg, allowed):
        raise _Bad
    operand = _read_ea(reader, mode, reg, size)
    return _insn(addr, word, reader, op, size=size, dst=operand, **kwargs)


def _ea_source(addr, word, reader, op, mode, reg, size, allowed, **kwargs):
    if not _allowed(mode, reg, allowed):
        raise _Bad
    operand = _read_ea(reader, mode, reg, size)
    return _insn(addr, word, reader, op, size=size, src=operand, **kwargs)


def _immediate_ea(addr, word, reader, op):
    field = (word >> 6) & 3
    if field == 3:
        raise _Bad
    size = _SIZE_BY_FIELD[field]
    mode = (word >> 3) & 7
    reg = word & 7
    if not _allowed(mode, reg, _DATA_ALTERABLE):
        raise _Bad
    value = _read_immediate(reader, size)
    source = EA('imm', value=value)
    destination = _read_ea(reader, mode, reg, size)
    return _insn(addr, word, reader, op, size=size, src=source, dst=destination)


def _immediate_special(addr, word, reader, op, size):
    value = _read_immediate(reader, size)
    return _insn(addr, word, reader, op, size=size, src=EA('imm', value=value))


def _dynamic_bit(addr, word, reader):
    op = ('btst', 'bchg', 'bclr', 'bset')[(word >> 6) & 3]
    mode = (word >> 3) & 7
    reg = word & 7
    allowed = _ALL_BUT_AREG if op == 'btst' else _DATA_ALTERABLE
    if not _allowed(mode, reg, allowed):
        raise _Bad
    size = 4 if mode == 0 else 1
    destination = _read_ea(reader, mode, reg, size)
    source = EA('dreg', reg=(word >> 9) & 7)
    return _insn(addr, word, reader, op, size=size, src=source, dst=destination)


def _static_bit(addr, word, reader):
    op = ('btst', 'bchg', 'bclr', 'bset')[(word >> 6) & 3]
    bit_number = reader.word()
    mode = (word >> 3) & 7
    reg = word & 7
    allowed = _DATA_ALTERABLE | frozenset({'pcdisp', 'pcindex'})
    if op != 'btst':
        allowed = _DATA_ALTERABLE
    if not _allowed(mode, reg, allowed):
        raise _Bad
    size = 4 if mode == 0 else 1
    destination = _read_ea(reader, mode, reg, size)
    source = EA('imm', value=bit_number)
    return _insn(addr, word, reader, op, size=size, src=source, dst=destination)


def _movep(addr, word, reader):
    mode = (word >> 6) & 3
    to_memory = mode >= 2
    size = 2 if (mode & 1) == 0 else 4
    data_register = (word >> 9) & 7
    displacement = _signed(reader.word(), 16)
    memory = EA('disp', reg=word & 7, disp=displacement)
    data = EA('dreg', reg=data_register)
    if to_memory:
        return _insn(
            addr, word, reader, 'movep', size=size,
            src=data, dst=memory, extra={'to_mem': True},
        )
    return _insn(
        addr, word, reader, 'movep', size=size,
        src=memory, dst=data, extra={'to_mem': False},
    )


def _line0(addr, word, reader):
    if word & 0x0100:
        if (word & 0x0038) == 0x0008:
            return _movep(addr, word, reader)
        return _dynamic_bit(addr, word, reader)
    group = word & 0x0F00
    if group == 0x0000:
        if word == 0x003C:
            return _immediate_special(addr, word, reader, 'ori_ccr', 1)
        if word == 0x007C:
            return _immediate_special(addr, word, reader, 'ori_sr', 2)
        return _immediate_ea(addr, word, reader, 'ori')
    if group == 0x0200:
        if word == 0x023C:
            return _immediate_special(addr, word, reader, 'andi_ccr', 1)
        if word == 0x027C:
            return _immediate_special(addr, word, reader, 'andi_sr', 2)
        return _immediate_ea(addr, word, reader, 'andi')
    if group == 0x0400:
        return _immediate_ea(addr, word, reader, 'subi')
    if group == 0x0600:
        return _immediate_ea(addr, word, reader, 'addi')
    if group == 0x0800:
        return _static_bit(addr, word, reader)
    if group == 0x0A00:
        if word == 0x0A3C:
            return _immediate_special(addr, word, reader, 'eori_ccr', 1)
        if word == 0x0A7C:
            return _immediate_special(addr, word, reader, 'eori_sr', 2)
        return _immediate_ea(addr, word, reader, 'eori')
    if group == 0x0C00:
        return _immediate_ea(addr, word, reader, 'cmpi')
    raise _Bad


def _line_move(addr, word, reader):
    line = word >> 12
    size = 1 if line == 1 else (4 if line == 2 else 2)
    source_mode = (word >> 3) & 7
    source_reg = word & 7
    destination_mode = (word >> 6) & 7
    destination_reg = (word >> 9) & 7
    source_allowed = _ALL_BUT_AREG if size == 1 else _ALL
    destination_allowed = _DATA_ALTERABLE
    if size != 1:
        destination_allowed = _DATA_ALTERABLE | frozenset({'areg'})
    if not _allowed(source_mode, source_reg, source_allowed):
        raise _Bad
    if not _allowed(destination_mode, destination_reg, destination_allowed):
        raise _Bad
    source = _read_ea(reader, source_mode, source_reg, size)
    destination = _read_ea(reader, destination_mode, destination_reg, size)
    op = 'movea' if destination_mode == 1 else 'move'
    return _insn(addr, word, reader, op, size=size, src=source, dst=destination)


def _alu_er(addr, word, reader, op, size, allowed):
    register = (word >> 9) & 7
    mode = (word >> 3) & 7
    reg = word & 7
    if not _allowed(mode, reg, allowed):
        raise _Bad
    source = _read_ea(reader, mode, reg, size)
    destination = EA('dreg', reg=register)
    return _insn(addr, word, reader, op, size=size, src=source, dst=destination)


def _alu_re(addr, word, reader, op, size):
    register = (word >> 9) & 7
    mode = (word >> 3) & 7
    reg = word & 7
    if not _allowed(mode, reg, _MEMORY_ALTERABLE):
        raise _Bad
    source = EA('dreg', reg=register)
    destination = _read_ea(reader, mode, reg, size)
    return _insn(addr, word, reader, op, size=size, src=source, dst=destination)


def _extra_register_pair(word, size, op, predec):
    high = (word >> 9) & 7
    low = word & 7
    if predec:
        source = EA('predec', reg=low)
        destination = EA('predec', reg=high)
    else:
        source = EA('dreg', reg=low)
        destination = EA('dreg', reg=high)
    return op, size, source, destination


def _line4(addr, word, reader):
    n = (word >> 9) & 7
    g = (word >> 6) & 7
    mode = (word >> 3) & 7
    reg = word & 7
    if g == 6:
        if not _allowed(mode, reg, _ALL_BUT_AREG):
            raise _Bad
        source = _read_ea(reader, mode, reg, 2)
        return _insn(
            addr, word, reader, 'chk', size=2,
            src=source, dst=EA('dreg', reg=n),
        )
    if g == 7:
        if not _allowed(mode, reg, _CONTROL):
            raise _Bad
        source = _read_ea(reader, mode, reg, 4)
        return _insn(
            addr, word, reader, 'lea', size=4,
            src=source, dst=EA('areg', reg=n),
        )
    if n <= 3:
        if g == 3:
            if n == 0:
                return _ea_operand(
                    addr, word, reader, 'move_from_sr',
                    mode, reg, 2, _DATA_ALTERABLE,
                )
            if n == 2:
                return _ea_source(
                    addr, word, reader, 'move_to_ccr',
                    mode, reg, 2, _ALL_BUT_AREG,
                )
            if n == 3:
                return _ea_source(
                    addr, word, reader, 'move_to_sr',
                    mode, reg, 2, _ALL_BUT_AREG,
                )
            raise _Bad
        if g > 2:
            raise _Bad
        op = ('negx', 'clr', 'neg', 'not')[n]
        return _ea_operand(
            addr, word, reader, op,
            mode, reg, _SIZE_BY_FIELD[g], _DATA_ALTERABLE,
        )
    if n == 4:
        if g == 0:
            return _ea_operand(
                addr, word, reader, 'nbcd', mode, reg, 1, _DATA_ALTERABLE,
            )
        if g == 1:
            if mode == 0:
                return _insn(
                    addr, word, reader, 'swap',
                    dst=EA('dreg', reg=reg),
                )
            if not _allowed(mode, reg, _CONTROL):
                raise _Bad
            source = _read_ea(reader, mode, reg, 4)
            return _insn(addr, word, reader, 'pea', size=4, src=source)
        if g == 2 or g == 3:
            size = 2 if g == 2 else 4
            if mode == 0:
                return _insn(
                    addr, word, reader, 'ext', size=size,
                    dst=EA('dreg', reg=reg),
                )
            return _movem(addr, word, reader, size, True, mode, reg)
        raise _Bad
    if n == 5:
        if g <= 2:
            return _ea_operand(
                addr, word, reader, 'tst',
                mode, reg, _SIZE_BY_FIELD[g], _DATA_ALTERABLE,
            )
        if g == 3:
            if word == 0x4AFC:
                raise _Bad
            return _ea_operand(
                addr, word, reader, 'tas', mode, reg, 1, _DATA_ALTERABLE,
            )
        raise _Bad
    if n == 6:
        if g == 2 or g == 3:
            return _movem(addr, word, reader, 2 if g == 2 else 4, False, mode, reg)
        raise _Bad
    if g == 1:
        return _line4_misc(addr, word, reader)
    if g == 2:
        if not _allowed(mode, reg, _CONTROL):
            raise _Bad
        source = _read_ea(reader, mode, reg, 4)
        if source.mode in ('absw', 'absl', 'pcdisp'):
            return _insn(
                addr, word, reader, 'jsr', size=0,
                src=source, target=source.value, flow='call',
            )
        return _insn(
            addr, word, reader, 'jsr', size=0,
            src=source, flow='callind',
        )
    if g == 3:
        if not _allowed(mode, reg, _CONTROL):
            raise _Bad
        source = _read_ea(reader, mode, reg, 4)
        if source.mode in ('absw', 'absl', 'pcdisp'):
            return _insn(
                addr, word, reader, 'jmp', size=0,
                src=source, target=source.value, flow='jump',
            )
        return _insn(
            addr, word, reader, 'jmp', size=0,
            src=source, flow='jumpind',
        )
    raise _Bad


def _line4_misc(addr, word, reader):
    low = word & 0xFF
    if 0x40 <= low <= 0x4F:
        return _insn(
            addr, word, reader, 'trap',
            extra={'vector': low & 0xF}, flow='trap',
        )
    if 0x50 <= low <= 0x57:
        displacement = _signed(reader.word(), 16)
        return _insn(
            addr, word, reader, 'link',
            src=EA('areg', reg=low & 7), extra={'disp': displacement},
        )
    if 0x58 <= low <= 0x5F:
        return _insn(
            addr, word, reader, 'unlk',
            src=EA('areg', reg=low & 7),
        )
    if 0x60 <= low <= 0x67:
        return _insn(
            addr, word, reader, 'move_usp',
            src=EA('areg', reg=low & 7), extra={'to_usp': True},
        )
    if 0x68 <= low <= 0x6F:
        return _insn(
            addr, word, reader, 'move_usp',
            dst=EA('areg', reg=low & 7), extra={'to_usp': False},
        )
    if word == 0x4E70:
        return _insn(addr, word, reader, 'reset')
    if word == 0x4E71:
        return _insn(addr, word, reader, 'nop')
    if word == 0x4E72:
        value = reader.word()
        return _insn(
            addr, word, reader, 'stop', size=2,
            src=EA('imm', value=value), flow='stop',
        )
    if word == 0x4E73:
        return _insn(addr, word, reader, 'rte', flow='rte')
    if word == 0x4E75:
        return _insn(addr, word, reader, 'rts', flow='ret')
    if word == 0x4E76:
        return _insn(addr, word, reader, 'trapv')
    if word == 0x4E77:
        return _insn(addr, word, reader, 'rtr', flow='ret')
    raise _Bad


def _movem_registers(mask, predec):
    if predec:
        return [15 - bit for bit in range(16) if mask & (1 << bit)]
    return [bit for bit in range(16) if mask & (1 << bit)]


def _movem(addr, word, reader, size, to_memory, mode, reg):
    allowed = _MOVEM_TO_MEMORY if to_memory else _MOVEM_FROM_MEMORY
    if not _allowed(mode, reg, allowed):
        raise _Bad
    mask = reader.word()
    memory = _read_ea(reader, mode, reg, size)
    predec = to_memory and memory.mode == 'predec'
    extra = {'to_mem': to_memory, 'regs': _movem_registers(mask, predec)}
    if to_memory:
        return _insn(
            addr, word, reader, 'movem', size=size,
            src=None, dst=memory, extra=extra,
        )
    return _insn(
        addr, word, reader, 'movem', size=size,
        src=memory, dst=None, extra=extra,
    )


def _line5(addr, word, reader):
    mode = (word >> 3) & 7
    reg = word & 7
    if (word & 0x00C0) == 0x00C0:
        condition = (word >> 8) & 0xF
        if (word & 0x00F8) == 0x00C8:
            displacement = _signed(reader.word(), 16)
            target = (addr + 2 + displacement) & 0xFFFFFFFF
            return _insn(
                addr, word, reader, 'dbcc',
                cond=condition, dst=EA('dreg', reg=reg),
                target=target, flow='cond',
            )
        return _ea_operand(
            addr, word, reader, 'scc',
            mode, reg, 1, _DATA_ALTERABLE, cond=condition,
        )
    op = 'subq' if (word & 0x0100) else 'addq'
    size = _SIZE_BY_FIELD[(word >> 6) & 3]
    allowed = _DATA_ALTERABLE
    if size != 1:
        allowed = _DATA_ALTERABLE | frozenset({'areg'})
    if not _allowed(mode, reg, allowed):
        raise _Bad
    count = ((word >> 9) & 7) or 8
    source = EA('imm', value=count)
    destination = _read_ea(reader, mode, reg, size)
    return _insn(
        addr, word, reader, op, size=size,
        src=source, dst=destination,
    )


def _line6(addr, word, reader):
    # Musashi gives the 68020 Bcc.L encoding priority, so it marks every
    # 0x6?FF word as a 68020-only instruction and thus invalid on a 68000.
    if (word & 0x00FF) == 0x00FF:
        raise _Bad
    condition = (word >> 8) & 0xF
    if (word & 0x00FF) == 0:
        displacement = _signed(reader.word(), 16)
    else:
        displacement = _signed(word & 0xFF, 8)
    target = (addr + 2 + displacement) & 0xFFFFFFFF
    if condition == 0:
        return _insn(
            addr, word, reader, 'bra',
            target=target, flow='jump',
        )
    if condition == 1:
        return _insn(
            addr, word, reader, 'bsr',
            target=target, flow='call',
        )
    return _insn(
        addr, word, reader, 'bcc',
        cond=condition, target=target, flow='cond',
    )


def _line7(addr, word, reader):
    if word & 0x0100:
        raise _Bad
    immediate = word & 0xFF
    value = immediate | 0xFFFFFF00 if immediate & 0x80 else immediate
    return _insn(
        addr, word, reader, 'moveq', size=4,
        src=EA('imm', value=value),
        dst=EA('dreg', reg=(word >> 9) & 7),
    )


def _line8(addr, word, reader):
    g = (word >> 6) & 7
    mode = (word >> 3) & 7
    reg = word & 7
    if g <= 2:
        return _alu_er(
            addr, word, reader, 'or',
            _SIZE_BY_FIELD[g], _ALL_BUT_AREG,
        )
    if g == 3 or g == 7:
        if not _allowed(mode, reg, _ALL_BUT_AREG):
            raise _Bad
        source = _read_ea(reader, mode, reg, 2)
        return _insn(
            addr, word, reader, 'divu' if g == 3 else 'divs', size=2,
            src=source, dst=EA('dreg', reg=(word >> 9) & 7),
        )
    size = _SIZE_BY_FIELD[g - 4]
    if g == 4 and mode in (0, 1):
        op, size, source, destination = _extra_register_pair(
            word, 1, 'sbcd', mode == 1,
        )
        return _insn(
            addr, word, reader, op, size=size,
            src=source, dst=destination,
        )
    if g == 5 and mode == 0:
        # PACK shadows OR.W Dn,Dm; PACK does not exist on the 68000.
        raise _Bad
    if g == 6 and mode == 0:
        # UNPK shadows OR.L Dn,Dm; UNPK does not exist on the 68000.
        raise _Bad
    return _alu_re(addr, word, reader, 'or', size)


def _line9(addr, word, reader):
    g = (word >> 6) & 7
    mode = (word >> 3) & 7
    reg = word & 7
    if g <= 2:
        size = _SIZE_BY_FIELD[g]
        return _alu_er(
            addr, word, reader, 'sub', size,
            _ALL_BUT_AREG if size == 1 else _ALL,
        )
    if g == 3 or g == 7:
        if not _allowed(mode, reg, _ALL):
            raise _Bad
        source = _read_ea(reader, mode, reg, 2 if g == 3 else 4)
        return _insn(
            addr, word, reader, 'suba', size=2 if g == 3 else 4,
            src=source, dst=EA('areg', reg=(word >> 9) & 7),
        )
    size = _SIZE_BY_FIELD[g - 4]
    if mode in (0, 1):
        op, size, source, destination = _extra_register_pair(
            word, size, 'subx', mode == 1,
        )
        return _insn(
            addr, word, reader, op, size=size,
            src=source, dst=destination,
        )
    return _alu_re(addr, word, reader, 'sub', size)


def _line_b(addr, word, reader):
    g = (word >> 6) & 7
    mode = (word >> 3) & 7
    reg = word & 7
    if g <= 2:
        size = _SIZE_BY_FIELD[g]
        return _alu_er(
            addr, word, reader, 'cmp', size,
            _ALL_BUT_AREG if size == 1 else _ALL,
        )
    if g == 3 or g == 7:
        if not _allowed(mode, reg, _ALL):
            raise _Bad
        source = _read_ea(reader, mode, reg, 2 if g == 3 else 4)
        return _insn(
            addr, word, reader, 'cmpa', size=2 if g == 3 else 4,
            src=source, dst=EA('areg', reg=(word >> 9) & 7),
        )
    size = _SIZE_BY_FIELD[g - 4]
    if mode == 1:
        return _insn(
            addr, word, reader, 'cmpm', size=size,
            src=EA('postinc', reg=reg),
            dst=EA('postinc', reg=(word >> 9) & 7),
        )
    if not _allowed(mode, reg, _DATA_ALTERABLE):
        raise _Bad
    destination = _read_ea(reader, mode, reg, size)
    return _insn(
        addr, word, reader, 'eor', size=size,
        src=EA('dreg', reg=(word >> 9) & 7), dst=destination,
    )


def _line_c(addr, word, reader):
    g = (word >> 6) & 7
    mode = (word >> 3) & 7
    reg = word & 7
    if g <= 2:
        return _alu_er(
            addr, word, reader, 'and',
            _SIZE_BY_FIELD[g], _ALL_BUT_AREG,
        )
    if g == 3 or g == 7:
        if not _allowed(mode, reg, _ALL_BUT_AREG):
            raise _Bad
        source = _read_ea(reader, mode, reg, 2)
        return _insn(
            addr, word, reader, 'mulu' if g == 3 else 'muls', size=2,
            src=source, dst=EA('dreg', reg=(word >> 9) & 7),
        )
    if g == 4 and mode in (0, 1):
        op, size, source, destination = _extra_register_pair(
            word, 1, 'abcd', mode == 1,
        )
        return _insn(
            addr, word, reader, op, size=size,
            src=source, dst=destination,
        )
    if g == 5 and mode == 0:
        return _insn(
            addr, word, reader, 'exg',
            src=EA('dreg', reg=(word >> 9) & 7),
            dst=EA('dreg', reg=reg),
        )
    if g == 5 and mode == 1:
        return _insn(
            addr, word, reader, 'exg',
            src=EA('areg', reg=(word >> 9) & 7),
            dst=EA('areg', reg=reg),
        )
    if g == 6 and mode == 1:
        return _insn(
            addr, word, reader, 'exg',
            src=EA('dreg', reg=(word >> 9) & 7),
            dst=EA('areg', reg=reg),
        )
    return _alu_re(addr, word, reader, 'and', _SIZE_BY_FIELD[g - 4])


def _line_d(addr, word, reader):
    g = (word >> 6) & 7
    mode = (word >> 3) & 7
    reg = word & 7
    if g <= 2:
        size = _SIZE_BY_FIELD[g]
        return _alu_er(
            addr, word, reader, 'add', size,
            _ALL_BUT_AREG if size == 1 else _ALL,
        )
    if g == 3 or g == 7:
        if not _allowed(mode, reg, _ALL):
            raise _Bad
        source = _read_ea(reader, mode, reg, 2 if g == 3 else 4)
        return _insn(
            addr, word, reader, 'adda', size=2 if g == 3 else 4,
            src=source, dst=EA('areg', reg=(word >> 9) & 7),
        )
    size = _SIZE_BY_FIELD[g - 4]
    if mode in (0, 1):
        op, size, source, destination = _extra_register_pair(
            word, size, 'addx', mode == 1,
        )
        return _insn(
            addr, word, reader, op, size=size,
            src=source, dst=destination,
        )
    return _alu_re(addr, word, reader, 'add', size)


_SHIFT_OPS = {
    (0, 0): 'asr', (0, 1): 'asl',
    (1, 0): 'lsr', (1, 1): 'lsl',
    (2, 0): 'roxr', (2, 1): 'roxl',
    (3, 0): 'ror', (3, 1): 'rol',
}


def _line_e(addr, word, reader):
    left = bool(word & 0x0100)
    if (word & 0x00C0) != 0x00C0:
        size = _SIZE_BY_FIELD[(word >> 6) & 3]
        shift_type = (word >> 3) & 3
        op = _SHIFT_OPS[(shift_type, int(left))]
        if word & 0x0020:
            source = EA('dreg', reg=(word >> 9) & 7)
        else:
            source = EA('imm', value=((word >> 9) & 7) or 8)
        return _insn(
            addr, word, reader, op, size=size,
            src=source, dst=EA('dreg', reg=word & 7),
        )
    if word & 0x0800:
        raise _Bad
    mode = (word >> 3) & 7
    reg = word & 7
    if not _allowed(mode, reg, _MEMORY_ALTERABLE):
        raise _Bad
    size = 2
    shift_type = (word >> 9) & 3
    op = _SHIFT_OPS[(shift_type, int(left))]
    destination = _read_ea(reader, mode, reg, size)
    return _insn(
        addr, word, reader, op, size=size,
        src=None, dst=destination,
    )


def _decode(addr, word, reader):
    line = word >> 12
    if line == 0:
        return _line0(addr, word, reader)
    if line <= 3:
        return _line_move(addr, word, reader)
    if line == 4:
        return _line4(addr, word, reader)
    if line == 5:
        return _line5(addr, word, reader)
    if line == 6:
        return _line6(addr, word, reader)
    if line == 7:
        return _line7(addr, word, reader)
    if line == 8:
        return _line8(addr, word, reader)
    if line == 9:
        return _line9(addr, word, reader)
    if line == 0xB:
        return _line_b(addr, word, reader)
    if line == 0xC:
        return _line_c(addr, word, reader)
    if line == 0xD:
        return _line_d(addr, word, reader)
    if line == 0xE:
        return _line_e(addr, word, reader)
    raise _Bad


def decode(rom, addr):
    try:
        if addr < 0 or addr + 2 > len(rom):
            raise _Short
        word = (rom[addr] << 8) | rom[addr + 1]
    except Exception:
        return Insn(addr=addr, length=2, op='illegal', flow='illegal', words=())
    reader = _Reader(rom, addr + 2)
    try:
        return _decode(addr, word, reader)
    except Exception:
        return _illegal(addr, word)


def _signed_text(value):
    if value < 0:
        return f"-${-value:X}"
    return f"${value:X}"


def _index_text(operand):
    register = f"{'a' if operand.xareg else 'd'}{operand.xreg}"
    size = 'l' if operand.xlong else 'w'
    return f"{register}.{size}"


def _ea_text(operand):
    if operand is None:
        return '?'
    mode = operand.mode
    if mode == 'dreg':
        return f"d{operand.reg}"
    if mode == 'areg':
        return f"a{operand.reg}"
    if mode == 'ind':
        return f"(a{operand.reg})"
    if mode == 'postinc':
        return f"(a{operand.reg})+"
    if mode == 'predec':
        return f"-(a{operand.reg})"
    if mode == 'disp':
        return f"({_signed_text(operand.disp)},a{operand.reg})"
    if mode == 'index':
        return (
            f"({_signed_text(operand.disp)},a{operand.reg},"
            f"{_index_text(operand)})"
        )
    if mode == 'absw':
        return f"(${operand.value:08X}).w"
    if mode == 'absl':
        return f"(${operand.value:08X}).l"
    if mode == 'pcdisp':
        return f"(${operand.value:08X},pc)"
    if mode == 'pcindex':
        return f"(${operand.value:08X},pc,{_index_text(operand)})"
    if mode == 'imm':
        return f"#${operand.value:X}"
    return '?'


def _sized(name, size):
    return {
        1: name + '.b',
        2: name + '.w',
        4: name + '.l',
    }.get(size, name)


def _register_list(registers):
    if not registers:
        return ''

    def name(register):
        if register >= 8:
            return f"a{register - 8}"
        return f"d{register}"

    step = 1 if len(registers) == 1 or registers[1] > registers[0] else -1
    runs = []
    start = previous = registers[0]
    for register in registers[1:]:
        same_class = (register >= 8) == (previous >= 8)
        if same_class and register == previous + step:
            previous = register
            continue
        runs.append((start, previous))
        start = previous = register
    runs.append((start, previous))
    return '/'.join(
        name(first) if first == last else f"{name(first)}-{name(last)}"
        for first, last in runs
    )


_BARE = frozenset({
    'rts', 'rte', 'rtr', 'nop', 'reset', 'trapv', 'illegal',
})
_UNARY = frozenset({
    'clr', 'neg', 'negx', 'not', 'tst', 'tas', 'nbcd', 'swap',
    'move_from_sr', 'ext',
})
_ALU_WITH_SIZE = frozenset({
    'move', 'movea', 'add', 'sub', 'and', 'or', 'eor', 'cmp',
    'adda', 'suba', 'cmpa', 'addi', 'subi', 'andi', 'ori', 'eori',
    'cmpi', 'addq', 'subq', 'addx', 'subx', 'cmpm', 'abcd', 'sbcd',
    'asl', 'asr', 'lsl', 'lsr', 'rol', 'ror', 'roxl', 'roxr',
})


def format_insn(insn):
    op = insn.op
    if op == 'illegal':
        if insn.words:
            return f"dc.w ${insn.words[0]:04X}"
        return 'illegal'
    if op in _BARE:
        return op
    if op == 'trap':
        return f"trap #${insn.extra.get('vector', 0):X}"
    if op == 'stop':
        return f"stop {_ea_text(insn.src)}"
    if op in ('bra', 'bsr', 'bcc'):
        condition = 0 if op == 'bra' else (1 if op == 'bsr' else insn.cond)
        mnemonic = 'bra' if op == 'bra' else (
            'bsr' if op == 'bsr' else f"b{CC_NAMES[condition]}"
        )
        suffix = '.s' if insn.length == 2 else '.w'
        target = insn.target if insn.target is not None else 0
        return f"{mnemonic}{suffix} ${target:08X}"
    if op == 'dbcc':
        mnemonic = f"db{CC_NAMES[insn.cond or 0]}"
        target = insn.target if insn.target is not None else 0
        return f"{mnemonic} {_ea_text(insn.dst)}, ${target:08X}"
    if op == 'scc':
        mnemonic = f"s{CC_NAMES[insn.cond or 0]}"
        return f"{mnemonic}.b {_ea_text(insn.dst)}"
    if op == 'moveq':
        return f"moveq {_ea_text(insn.src)}, {_ea_text(insn.dst)}"
    if op == 'movem':
        mnemonic = _sized('movem', insn.size)
        registers = _register_list(insn.extra.get('regs', []))
        if insn.extra.get('to_mem'):
            return f"{mnemonic} {registers}, {_ea_text(insn.dst)}"
        return f"{mnemonic} {_ea_text(insn.src)}, {registers}"
    if op == 'movep':
        mnemonic = _sized('movep', insn.size)
        return f"{mnemonic} {_ea_text(insn.src)}, {_ea_text(insn.dst)}"
    if op == 'ori_ccr' or op == 'andi_ccr' or op == 'eori_ccr':
        base = op.split('_')[0]
        return f"{base}.b {_ea_text(insn.src)}, ccr"
    if op == 'ori_sr' or op == 'andi_sr' or op == 'eori_sr':
        base = op.split('_')[0]
        return f"{base}.w {_ea_text(insn.src)}, sr"
    if op == 'move_to_ccr':
        return f"move.w {_ea_text(insn.src)}, ccr"
    if op == 'move_to_sr':
        return f"move.w {_ea_text(insn.src)}, sr"
    if op == 'move_from_sr':
        return f"move.w sr, {_ea_text(insn.dst)}"
    if op == 'move_usp':
        if insn.extra.get('to_usp'):
            return f"move {_ea_text(insn.src)}, usp"
        return f"move usp, {_ea_text(insn.dst)}"
    if op == 'link':
        displacement = insn.extra.get('disp', 0)
        return f"link {_ea_text(insn.src)}, #{_signed_text(displacement)}"
    if op == 'unlk':
        return f"unlk {_ea_text(insn.src)}"
    if op == 'pea':
        return f"pea {_ea_text(insn.src)}"
    if op == 'jmp' or op == 'jsr':
        if insn.target is not None:
            return f"{op} ${insn.target:08X}"
        return f"{op} {_ea_text(insn.src)}"
    if op == 'exg':
        return f"exg {_ea_text(insn.src)}, {_ea_text(insn.dst)}"
    if op == 'lea':
        return f"lea {_ea_text(insn.src)}, {_ea_text(insn.dst)}"
    if op in ('btst', 'bchg', 'bclr', 'bset'):
        return f"{op} {_ea_text(insn.src)}, {_ea_text(insn.dst)}"
    if op == 'chk' or op in ('mulu', 'muls', 'divu', 'divs'):
        return f"{op}.w {_ea_text(insn.src)}, {_ea_text(insn.dst)}"
    if op in _UNARY:
        return f"{_sized(op, insn.size)} {_ea_text(insn.dst)}"
    mnemonic = _sized(op, insn.size) if op in _ALU_WITH_SIZE else op
    if insn.src is not None and insn.dst is not None:
        return f"{mnemonic} {_ea_text(insn.src)}, {_ea_text(insn.dst)}"
    if insn.dst is not None:
        return f"{mnemonic} {_ea_text(insn.dst)}"
    if insn.src is not None:
        return f"{mnemonic} {_ea_text(insn.src)}"
    return mnemonic
