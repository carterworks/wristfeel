#!/usr/bin/env python3
"""Extract the PCM sample table and write one WAV per sample.

The table at 0x000CC100 holds 59 records of 16 bytes.  The 68000 sender at
0x000C86EE/0x000C8720/0x000C88AE reads the first two longwords (a 32-bit ROM
address and a 32-bit length) and splits them into the 10-byte mailbox record
the Z80 driver expects.  The driver at 0x000CC599 streams the bytes through
the YM2612 DAC at a fixed rate: one byte per 429 T-states of its playback
loop.  The bytes are unsigned 8-bit DAC codes with 0x80 as the centre.

This module decodes that playback loop from the ROM itself and refuses any
opcode it does not know, so a changed image fails loudly instead of silently
producing a wrong rate.
"""

import argparse
import json
import os
import struct

TABLE_ADDRESS = 0x000CC100
TABLE_COUNT = 59
RECORD_SIZE = 16
SAMPLE_AREA_START = 0x000DDB7A
SAMPLE_AREA_END = 0x0011A6E4

Z80_IMAGE_ADDRESS = 0x000CC599
Z80_IMAGE_SIZE = 0x165B
MASTER_CLOCK = 53693175
Z80_CLOCK_DIVISOR = 15
Z80_CLOCK = MASTER_CLOCK // Z80_CLOCK_DIVISOR

SAMPLE_FORMAT = "unsigned 8-bit PCM, 0x80 centre"

PLAYBACK_LOOPS = (
    ("two-slot", 0x0064, 0x00B9),
    ("slot-a", 0x00F4, 0x0149),
    ("slot-b", 0x0167, 0x01BC),
)

DELAY_LOOP_EXTRA = 32

R8 = ("b", "c", "d", "e", "h", "l", "(hl)", "a")
RP = ("bc", "de", "hl", "sp")
COND = ("nz", "z", "nc", "c", "po", "pe", "p", "m")
ALU = ("add", "adc", "sub", "sbc", "and", "xor", "or", "cp")


class PcmError(Exception):
    pass


class DecodeError(PcmError):
    pass


class Insn:
    def __init__(self, addr, length, text, tstates, target=None, imm=None):
        self.addr = addr
        self.length = length
        self.text = text
        self.tstates = tstates
        self.target = target
        self.imm = imm

    @property
    def next_addr(self):
        return self.addr + self.length


FIXED = {
    0x00: ("nop", 1, 4),
    0x02: ("ld (bc),a", 1, 7),
    0x03: ("inc bc", 1, 6),
    0x08: ("ex af,af'", 1, 4),
    0x0A: ("ld a,(bc)", 1, 7),
    0x0B: ("dec bc", 1, 6),
    0x12: ("ld (de),a", 1, 7),
    0x13: ("inc de", 1, 6),
    0x1A: ("ld a,(de)", 1, 7),
    0x1B: ("dec de", 1, 6),
    0x1F: ("rra", 1, 4),
    0x23: ("inc hl", 1, 6),
    0x2B: ("dec hl", 1, 6),
    0x2F: ("cpl", 1, 4),
    0x37: ("scf", 1, 4),
    0x3F: ("ccf", 1, 4),
    0x76: ("halt", 1, 4),
    0x77: ("ld (hl),a", 1, 7),
    0x7E: ("ld a,(hl)", 1, 7),
    0xC9: ("ret", 1, 10),
    0xD9: ("exx", 1, 4),
    0xE9: ("jp (hl)", 1, 4),
    0xF9: ("ld sp,hl", 1, 6),
}


def _byte(image, addr):
    if addr < 0 or addr >= len(image):
        raise DecodeError("byte outside image at 0x%04X" % addr)
    return image[addr]


def _word(image, addr):
    return _byte(image, addr) | (_byte(image, addr + 1) << 8)


def _signed_disp(value):
    return value - 256 if value >= 128 else value


def decode_insn(image, addr):
    opcode = _byte(image, addr)
    if opcode == 0xCB:
        second = _byte(image, addr + 1)
        if 0x40 <= second <= 0x7F and (second & 7) == 6:
            return Insn(addr, 2, "bit %d,(hl)" % ((second >> 3) & 7), 12)
        raise DecodeError("CB opcode at 0x%04X" % addr)
    if opcode == 0x18:
        disp = _signed_disp(_byte(image, addr + 1))
        target = (addr + 2 + disp) & 0xFFFF
        return Insn(addr, 2, "jr 0x%04X" % target, 12, target=target)
    if opcode in (0x10, 0x20, 0x28, 0x30, 0x38):
        mnemonic = "djnz" if opcode == 0x10 else "jr %s" % COND[(opcode - 0x20) >> 3]
        disp = _signed_disp(_byte(image, addr + 1))
        target = (addr + 2 + disp) & 0xFFFF
        return Insn(addr, 2, "%s 0x%04X" % (mnemonic, target), 7, target=target)
    if opcode in FIXED:
        text, length, tstates = FIXED[opcode]
        return Insn(addr, length, text, tstates)
    if 0x40 <= opcode <= 0x7F:
        dst = R8[(opcode >> 3) & 7]
        src = R8[opcode & 7]
        length = 1
        tstates = 7 if "(hl)" in (dst, src) else 4
        return Insn(addr, length, "ld %s,%s" % (dst, src), tstates)
    if 0x80 <= opcode <= 0xBF:
        operation = ALU[(opcode >> 3) & 7]
        operand = R8[opcode & 7]
        text = ("%s a" % operation if operand == "a"
                else "%s a,%s" % (operation, operand))
        return Insn(addr, 1, text, 7 if operand == "(hl)" else 4)
    if (opcode & 0xC7) in (0x04, 0x05):
        register = R8[(opcode >> 3) & 7]
        mnemonic = "dec" if opcode & 8 else "inc"
        return Insn(addr, 1, "%s %s" % (mnemonic, register),
                    11 if register == "(hl)" else 4)
    if (opcode & 0xC7) == 0x06:
        register = R8[(opcode >> 3) & 7]
        value = _byte(image, addr + 1)
        return Insn(addr, 2, "ld %s,0x%02X" % (register, value),
                    10 if register == "(hl)" else 7, imm=value)
    if (opcode & 0xCF) == 0x01:
        register = RP[(opcode >> 4) & 3]
        value = _word(image, addr + 1)
        return Insn(addr, 3, "ld %s,0x%04X" % (register, value), 10, imm=value)
    if (opcode & 0xCF) == 0x03:
        register = RP[(opcode >> 4) & 3]
        mnemonic = "dec" if opcode & 8 else "inc"
        return Insn(addr, 1, "%s %s" % (mnemonic, register), 6)
    if opcode == 0x32:
        return Insn(addr, 3, "ld (0x%04X),a" % _word(image, addr + 1), 13)
    if opcode == 0x3A:
        return Insn(addr, 3, "ld a,(0x%04X)" % _word(image, addr + 1), 13)
    if opcode == 0xC3:
        target = _word(image, addr + 1)
        return Insn(addr, 3, "jp 0x%04X" % target, 10, target=target)
    if (opcode & 0xC7) == 0xC2:
        target = _word(image, addr + 1)
        condition = COND[(opcode - 0xC2) >> 3]
        return Insn(addr, 3, "jp %s,0x%04X" % (condition, target), 10, target=target)
    if (opcode & 0xC7) == 0xC0:
        condition = COND[(opcode - 0xC0) >> 3]
        return Insn(addr, 1, "ret %s" % condition, 5)
    if (opcode & 0xC7) == 0xC4:
        target = _word(image, addr + 1)
        condition = COND[(opcode - 0xC4) >> 3]
        return Insn(addr, 3, "call %s,0x%04X" % (condition, target), 10, target=target)
    if opcode == 0xCD:
        target = _word(image, addr + 1)
        return Insn(addr, 3, "call 0x%04X" % target, 17, target=target)
    raise DecodeError("unknown opcode 0x%02X at 0x%04X" % (opcode, addr))


def decode_range(image, start, end):
    insns = []
    addr = start
    while addr < end:
        insn = decode_insn(image, addr)
        if insn.next_addr > end:
            raise DecodeError("instruction at 0x%04X crosses the loop end" % addr)
        insns.append(insn)
        addr = insn.next_addr
    if addr != end:
        raise DecodeError("decoded 0x%04X, expected 0x%04X" % (addr, end))
    return insns


def loop_cost(insns):
    total = 0
    for index, insn in enumerate(insns):
        total += insn.tstates
        if (insn.text == "ld a,0x03" and index + 2 < len(insns)
                and insns[index + 1].text == "dec a"
                and insns[index + 2].text.startswith("jr nz")
                and insns[index + 2].target == insns[index + 1].addr):
            total += DELAY_LOOP_EXTRA
    return total


def z80_image(rom):
    start = Z80_IMAGE_ADDRESS
    end = start + Z80_IMAGE_SIZE
    if end > len(rom):
        raise PcmError("Z80 image runs past the end of the ROM")
    return rom[start:end]


def loop_analysis(rom):
    image = z80_image(rom)
    analysis = []
    for name, start, end in PLAYBACK_LOOPS:
        insns = decode_range(image, start, end)
        analysis.append({
            "name": name,
            "start": start,
            "end": end,
            "instructions": len(insns),
            "tstates": loop_cost(insns),
            "listing": [(insn.addr, insn.text, insn.tstates) for insn in insns],
        })
    costs = {entry["tstates"] for entry in analysis}
    if len(costs) != 1:
        raise PcmError("playback loops differ in length: %s" % sorted(costs))
    return analysis


def sample_rate(rom):
    tstates = loop_analysis(rom)[0]["tstates"]
    return Z80_CLOCK / tstates, tstates


def read_u32(rom, offset):
    if offset + 4 > len(rom):
        raise PcmError("read past the end of the ROM at 0x%06X" % offset)
    return struct.unpack_from(">I", rom, offset)[0]


def parse_records(rom):
    records = []
    for index in range(TABLE_COUNT):
        offset = TABLE_ADDRESS + index * RECORD_SIZE
        address = read_u32(rom, offset)
        length = read_u32(rom, offset + 4)
        tail = rom[offset + 8:offset + RECORD_SIZE]
        records.append({
            "index": index + 1,
            "address": address,
            "length": length,
            "tail": tail,
        })
    return records


def check_record_range(record):
    start = record["address"]
    end = start + record["length"]
    if start < SAMPLE_AREA_START or end > SAMPLE_AREA_END:
        raise PcmError("sample %d range 0x%06X..0x%06X is outside 0x%06X..0x%06X"
                       % (record["index"], start, end,
                          SAMPLE_AREA_START, SAMPLE_AREA_END))
    return start, end


def wav_bytes(data, rate):
    if not 1 <= rate <= 0xFFFFFFFF:
        raise PcmError("sample rate out of range: %r" % (rate,))
    if len(data) > 0xFFFFFFFF - 36:
        raise PcmError("sample data too large for a WAV chunk")
    pad = len(data) & 1
    header = struct.pack(
        "<4sI4s4sIHHIIHH4sI",
        b"RIFF", 36 + len(data) + pad, b"WAVE",
        b"fmt ", 16, 1, 1, rate, rate, 1, 8,
        b"data", len(data),
    )
    payload = bytes(data) + (b"\x00" if pad else b"")
    return header + payload


def write_wav(path, data, rate):
    with open(path, "wb") as handle:
        handle.write(wav_bytes(data, rate))


def sound_usage(rom):
    sfx = {}
    for entry in range(36):
        offset = 0x000C849A + entry * 4
        sample = rom[offset]
        if 1 <= sample <= TABLE_COUNT:
            sfx.setdefault(sample, []).append(0x92 + entry)
    instruments = {}
    for entry in range(46):
        offset = 0x000C83E2 + entry * 4
        sample = rom[offset]
        if 1 <= sample <= TABLE_COUNT:
            instruments.setdefault(sample, []).append(entry + 1)
    return sfx, instruments


def build(rom, out_dir):
    rate, tstates = sample_rate(rom)
    records = parse_records(rom)
    os.makedirs(out_dir, exist_ok=True)
    sfx, instruments = sound_usage(rom)
    manifest = {
        "format": SAMPLE_FORMAT,
        "table": "0x%06X" % TABLE_ADDRESS,
        "record_count": TABLE_COUNT,
        "record_size": RECORD_SIZE,
        "sample_area": ["0x%06X" % SAMPLE_AREA_START, "0x%06X" % SAMPLE_AREA_END],
        "z80_image": "0x%06X" % Z80_IMAGE_ADDRESS,
        "z80_clock_hz": Z80_CLOCK,
        "tstates_per_sample": tstates,
        "rate_hz_exact": rate,
        "rate_hz": int(round(rate)),
        "loop": False,
        "samples": [],
    }
    for record in records:
        start, end = check_record_range(record)
        data = rom[start:end]
        if len(data) != record["length"]:
            raise PcmError("sample %d is truncated by the ROM end" % record["index"])
        name = "pcm_%03d.wav" % record["index"]
        write_wav(os.path.join(out_dir, name), data, int(round(rate)))
        manifest["samples"].append({
            "index": record["index"],
            "file": name,
            "rom_start": "0x%06X" % start,
            "rom_end": "0x%06X" % end,
            "length": record["length"],
            "rate_hz": rate,
            "loop": False,
            "duration_s": record["length"] / rate,
            "sound_ids": ["0x%02X" % value for value in sfx.get(record["index"], [])],
            "instruments": instruments.get(record["index"], []),
        })
    with open(os.path.join(out_dir, "manifest.json"), "w", encoding="utf-8",
              newline="\n") as handle:
        json.dump(manifest, handle, indent=2, sort_keys=False)
        handle.write("\n")
    return manifest


def read_rom(path):
    try:
        with open(path, "rb") as handle:
            return handle.read()
    except OSError as error:
        raise PcmError("cannot read ROM: %s" % error)


def main(argv=None):
    parser = argparse.ArgumentParser(description="extract the PCM samples")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--show-loop", action="store_true",
                        help="print the decoded playback loop and its cost")
    args = parser.parse_args(argv)
    rom = read_rom(args.rom)
    try:
        if args.show_loop:
            for entry in loop_analysis(rom):
                print("%s 0x%04X-0x%04X: %d instructions, %d T-states"
                      % (entry["name"], entry["start"], entry["end"],
                         entry["instructions"], entry["tstates"]))
                for addr, text, tstates in entry["listing"]:
                    print("  %04X  %-16s %2d" % (addr, text, tstates))
        manifest = build(rom, args.out)
    except PcmError as error:
        print("error: %s" % error)
        return 1
    print("samples=%d bytes=%d rate=%.2f Hz (%d T-states)"
          % (len(manifest["samples"]),
             sum(sample["length"] for sample in manifest["samples"]),
             manifest["rate_hz_exact"], manifest["tstates_per_sample"]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
