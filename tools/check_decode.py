#!/usr/bin/env python3
import os
import struct
import sys

try:
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__))))
    from m68k.decode import decode
except Exception as error:
    print(f"FAIL: check-decode (cannot import tools/m68k/decode.py: {error})")
    sys.exit(1)

MAX_REPORTED = 40

BCC_NAMES = {
    "bhi", "bls", "bcc", "bcs", "bne", "beq", "bvc", "bvs",
    "bpl", "bmi", "bge", "blt", "bgt", "ble",
}
SCC_NAMES = {
    "st", "sf", "shi", "sls", "scc", "scs", "sne", "seq",
    "svc", "svs", "spl", "smi", "sge", "slt", "sgt", "sle",
}
DBCC_NAMES = {
    "dbt", "dbf", "dbra", "dbhi", "dbls", "dbcc", "dbcs", "dbne", "dbeq",
    "dbvc", "dbvs", "dbpl", "dbmi", "dbge", "dblt", "dbgt", "dble",
}


def normalize_mnemonic(text):
    tokens = text.split()
    if not tokens:
        return ""
    name = tokens[0].lower()
    for suffix in (".b", ".w", ".l", ".s"):
        if name.endswith(suffix):
            name = name[:-2]
            break
    if name in BCC_NAMES:
        return "bcc"
    if name in SCC_NAMES:
        return "scc"
    if name in DBCC_NAMES:
        return "dbcc"
    return name


def mnemonic_matches(our_op, mnemonic):
    return our_op == mnemonic or our_op.startswith(mnemonic + "_")


def main():
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} <dasm_all.txt>")
        return 2

    lines = 0
    mismatches = 0
    reported = 0

    with open(sys.argv[1], "r", encoding="utf-8") as dump:
        for raw_line in dump:
            line = raw_line.rstrip("\n")
            lines += 1
            parts = line.split(None, 7)
            if len(parts) < 7:
                continue
            words = [int(word, 16) for word in parts[:5]]
            valid = int(parts[5])
            expected_length = int(parts[6])
            text = parts[7] if len(parts) > 7 else ""

            buf = (
                b"\x00" * 0x1000
                + struct.pack(">5H", *words)
                + b"\x00" * 16
            )

            try:
                instruction = decode(buf, 0x1000)
                op = instruction.op
                length = instruction.length
                flow = instruction.flow
            except Exception as error:
                mismatches += 1
                if reported < MAX_REPORTED:
                    print(f"MISMATCH {line} | ours: EXCEPTION {error}")
                    reported += 1
                continue

            if valid == 0:
                matched = flow == "illegal"
            else:
                mnemonic = normalize_mnemonic(text)
                matched = length == expected_length and mnemonic_matches(op, mnemonic)
                if mnemonic == "illegal":
                    matched = matched and op == "illegal"
                else:
                    matched = matched and flow != "illegal"

            if not matched:
                mismatches += 1
                if reported < MAX_REPORTED:
                    print(
                        f"MISMATCH {line} | ours: op={op} length={length} flow={flow}"
                    )
                    reported += 1

    print(f"lines={lines} mismatches={mismatches}")
    if mismatches == 0:
        print("PASS: check-decode")
        return 0
    print(f"FAIL: check-decode mismatches={mismatches}")
    return 1


if __name__ == "__main__":
    sys.exit(main())
