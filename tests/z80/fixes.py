"""Decoder and operand facts that the C programs cannot observe.

These are the length-4 ED loads, the two-byte DD/FD forms without a padded
buffer, and the operand byte positions `operand_byte_offsets` reports.
"""

from z80.decode import decode
from z80.emit import operand_byte_offsets

ED_LOADS = ("ED 43 34 12", "ED 4B 34 12", "ED 53 34 12", "ED 5B 34 12",
            "ED 63 34 12", "ED 6B 34 12", "ED 73 34 12", "ED 7B 34 12")

TWO_BYTE_INDEXED = (0x09, 0x19, 0x29, 0x39, 0x23, 0x2B, 0xE1, 0xE3, 0xE5,
                    0xE9, 0xF9)


def _decode_exact(text):
    return decode(bytes.fromhex(text), 0)


def _offset_cases():
    return {
        "ED 43 34 12": {2: "imm", 3: "imm"},
        "ED 4B 34 12": {2: "imm", 3: "imm"},
        "02": {},
        "0A": {},
        "12": {},
        "1A": {},
        "32 34 12": {1: "imm", 2: "imm"},
        "3A 34 12": {1: "imm", 2: "imm"},
        "22 34 12": {1: "imm", 2: "imm"},
        "2A 34 12": {1: "imm", 2: "imm"},
        "DD 21 34 12": {2: "imm", 3: "imm"},
        "DD 22 34 12": {2: "imm", 3: "imm"},
        "DD 70 05": {2: "disp"},
        "DD 36 05 66": {2: "disp", 3: "imm"},
    }


def run():
    failures = []

    for text in ED_LOADS:
        insn = _decode_exact(text)
        if insn.length != 4 or insn.next_addr != 4:
            failures.append("%s length=%d next=%04X, want 4/0004"
                            % (text, insn.length, insn.next_addr))

    for prefix in (0xDD, 0xFD):
        for opcode in TWO_BYTE_INDEXED:
            data = bytes([prefix, opcode])
            try:
                insn = decode(data, 0)
            except Exception as error:
                failures.append("%02X %02X needs a padded buffer: %s"
                                % (prefix, opcode, error))
                continue
            if insn.length != 2:
                failures.append("%02X %02X length=%d, want 2"
                                % (prefix, opcode, insn.length))

    for text, wanted in _offset_cases().items():
        insn = _decode_exact(text)
        got = operand_byte_offsets(insn)
        if got != wanted:
            failures.append("%s operands=%s, want %s"
                            % (text, got, wanted))
        for offset in got:
            if offset >= insn.length:
                failures.append("%s operand offset %d is outside the "
                                "instruction" % (text, offset))

    for failure in failures:
        print("FAIL fixes %s" % failure)
    return 0 if not failures else 1
