#!/usr/bin/env python3
"""Statistics and comparison for reference sound register-write logs.

The log written by refemu --ym-log has one event per line:

    <time> ym <port 0-3> <value hex> <who>
    <time> psg <value hex> <who>

with `frame <n> <time>` at each frame boundary and `end <time>` at the end.
The renderer-compatible log written by refemu --ym-render-log omits the who
column and the frame lines; both forms are accepted here.

Times are master clock cycles from power-on.
"""
import argparse
import hashlib
import struct
import sys
from collections import Counter
from pathlib import Path

MCLK_PER_SECOND = 53693175
DEFAULT_MCLK_PER_FRAME = 896040
HASH_COLUMNS = ("fb", "ram", "vram", "cram", "vsram", "regs")


def parse_int(text):
    return int(text, 0)


def iter_log(path):
    """Yield ('frame', n, time), ('event', time, kind, port, value, who, frame) and ('end', time)."""
    frame = None
    with open(path, "r", encoding="utf-8") as source:
        for line_no, line in enumerate(source, 1):
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            fields = line.split()
            head = fields[0]
            if head == "frame":
                if len(fields) != 3:
                    raise ValueError(f"{path}:{line_no}: bad frame line")
                frame = int(fields[1])
                yield ("frame", frame, int(fields[2]))
                continue
            if head == "end":
                if len(fields) != 2:
                    raise ValueError(f"{path}:{line_no}: bad end line")
                yield ("end", int(fields[1]))
                continue
            if head == "capped":
                yield ("capped", int(fields[1]))
                continue
            time = int(head)
            if len(fields) < 3:
                raise ValueError(f"{path}:{line_no}: short event line")
            kind = fields[1]
            if kind == "status":
                continue
            if kind == "ym":
                if len(fields) not in (4, 5):
                    raise ValueError(f"{path}:{line_no}: bad ym line")
                port = int(fields[2])
                value = int(fields[3], 16) if len(fields) == 5 else int(fields[3], 10)
                who = fields[4] if len(fields) == 5 else None
            elif kind == "psg":
                if len(fields) not in (3, 4):
                    raise ValueError(f"{path}:{line_no}: bad psg line")
                port = None
                value = int(fields[2], 16) if len(fields) == 4 else int(fields[2], 10)
                who = fields[3] if len(fields) == 4 else None
            else:
                raise ValueError(f"{path}:{line_no}: unknown event {kind!r}")
            if not 0 <= value <= 255:
                raise ValueError(f"{path}:{line_no}: value out of range")
            yield ("event", time, kind, port, value, who, frame)


def load_events(path):
    events = []
    frames = []
    end_time = None
    for item in iter_log(path):
        if item[0] == "frame":
            frames.append((item[1], item[2]))
        elif item[0] == "event":
            events.append(item[1:])
        elif item[0] == "end":
            end_time = item[1]
    return events, frames, end_time


def log_times(path):
    times = []
    for item in iter_log(path):
        if item[0] == "frame":
            times.append(item[2])
        elif item[0] == "event":
            times.append(item[1])
        elif item[0] == "end":
            times.append(item[1])
    return times


def frame_count(frames):
    return frames[-1][0] + 1 if frames else 0


def per_frame_counts(events, frames, mclk_per_frame):
    counts = Counter()
    for time, kind, _port, _value, _who, frame in events:
        index = frame if frame is not None else time // mclk_per_frame
        counts[index] += 1
    return counts


def resolve_registers(events):
    latch = [0, 0]
    registers = Counter()
    latches = Counter()
    values = Counter()
    for _time, kind, port, value, _who, _frame in events:
        if kind != "ym":
            continue
        part = port >> 1
        if port & 1:
            reg = (part << 8) | latch[part]
            registers[reg] += 1
            values[(reg, value)] += 1
        else:
            latch[part] = value
            latches[(part, value)] += 1
    return registers, latches, values


def dac_periods(events):
    enabled = False
    started = None
    periods = []
    writes = 0
    latch = [0, 0]
    for time, kind, port, value, _who, _frame in events:
        if kind != "ym":
            continue
        part = port >> 1
        if port & 1:
            if (part << 8) | latch[part] == 0x2B:
                writes += 1
                on = bool(value & 0x80)
                if on and not enabled:
                    enabled = True
                    started = time
                elif not on and enabled:
                    enabled = False
                    periods.append((started, time))
        else:
            latch[part] = value
    if enabled:
        periods.append((started, None))
    return writes, periods


def format_time(value):
    return f"{value} ({value / MCLK_PER_SECOND:.3f}s)"


def command_stats(args):
    events, frames, end_time = load_events(args.log)
    if not events:
        print(f"FAIL: stats {args.log} has no events")
        return 1
    first = events[0][0]
    last = events[-1][0]
    ordered = all(a[0] <= b[0] for a, b in zip(events, events[1:]))
    frame_total = frame_count(frames)
    derived_frames = False
    if not frame_total and end_time:
        frame_total = round(end_time / DEFAULT_MCLK_PER_FRAME)
        derived_frames = True
    mclk_per_frame = DEFAULT_MCLK_PER_FRAME
    if end_time and frame_total:
        mclk_per_frame = end_time // frame_total
    counts = per_frame_counts(events, frames, mclk_per_frame)

    print(f"log: {args.log}")
    print(f"events: {len(events)}  frames: {frame_total}{' (derived)' if derived_frames else ''}  "
          f"time-ordered: {'yes' if ordered else 'no'}")
    print(f"first: {format_time(first)}  last: {format_time(last)}  end: {format_time(end_time) if end_time is not None else '-'}")
    if counts:
        values = [counts.get(i, 0) for i in range(frame_total or max(counts) + 1)]
        print(f"per frame: mean={sum(values) / len(values):.3f} min={min(values)} max={max(values)}")
    by_source = Counter()
    by_kind = Counter()
    by_port = Counter()
    for _time, kind, port, _value, who, _frame in events:
        by_kind[kind] += 1
        by_source[who or "unknown"] += 1
        if kind == "ym":
            by_port[port] += 1
    print("per kind: " + ", ".join(f"{k}={v}" for k, v in sorted(by_kind.items())))
    print("per source: " + ", ".join(f"{k}={v}" for k, v in sorted(by_source.items())))
    print("per port: " + ", ".join(f"{k}={v}" for k, v in sorted(by_port.items())))

    registers, latches, reg_values = resolve_registers(events)
    print("ym registers written (resolved data writes):")
    if registers:
        for reg, count in sorted(registers.items()):
            part = "p1" if reg >= 0x100 else "p0"
            print(f"  {part} {reg & 0xff:02x} {count}")
    else:
        print("  none")
    print("ym address latches written:")
    if latches:
        for (part, value), count in sorted(latches.items()):
            print(f"  p{part} {value:02x} {count}")
    else:
        print("  none")

    psg_latch = None
    psg_regs = Counter()
    psg_values = Counter()
    for _time, kind, _port, value, _who, _frame in events:
        if kind != "psg":
            continue
        psg_values[value] += 1
        if value & 0x80:
            psg_latch = (value >> 4) & 7
        if psg_latch is not None:
            psg_regs[psg_latch] += 1
    print("psg latched registers written:")
    if psg_regs:
        names = {0: "tone0", 1: "volume0", 2: "tone1", 3: "volume1",
                 4: "tone2", 5: "volume2", 6: "noise", 7: "noise-volume"}
        for reg, count in sorted(psg_regs.items()):
            print(f"  {reg} {names[reg]} {count}")
    else:
        print("  none")

    dac_writes, periods = dac_periods(events)
    print(f"dac control writes (0x2B): {dac_writes}")
    if periods:
        for start, stop in periods:
            if stop is None:
                print(f"  dac enabled from {format_time(start)} (still on at end)")
            else:
                print(f"  dac enabled {format_time(start)} .. {format_time(stop)}")
    else:
        print("  dac never enabled")

    timer_values = Counter()
    lfo_values = Counter()
    ssg = Counter()
    ch3 = Counter()
    dac_values = Counter()
    for (reg, value), count in reg_values.items():
        base = reg & 0xff
        if base in (0x24, 0x25, 0x26, 0x27):
            timer_values[(reg >> 8, base, value)] += count
        if base == 0x22:
            lfo_values[(reg >> 8, value)] += count
        if 0x90 <= base <= 0x9f and value & 0x08:
            ssg[(reg, value)] += count
        if base == 0x27:
            ch3[(reg >> 8, (value >> 6) & 3, value)] += count
        if base == 0x2b:
            dac_values[(reg >> 8, value)] += count
    print("timer registers (reg=value): " + (", ".join(
        f"p{part} {reg:02x}={value}:{count}"
        for (part, reg, value), count in sorted(timer_values.items())) or "none"))
    print("lfo register 0x22 (value): " + (", ".join(
        f"p{part}={value}:{count}" for (part, value), count in sorted(lfo_values.items())) or "none"))
    print("ssg-eg writes with bit3 set (reg=value): " + (", ".join(
        f"p{reg >> 8} {reg & 0xff:02x}={value}:{count}"
        for (reg, value), count in sorted(ssg.items())) or "none"))
    print("channel-3 mode register 0x27 (mode=value): " + (", ".join(
        f"p{part} mode={mode} value={value:02x}:{count}"
        for (part, mode, value), count in sorted(ch3.items())) or "none"))
    print("dac control register 0x2B (value): " + (", ".join(
        f"p{part}={value:02x}:{count}" for (part, value), count in sorted(dac_values.items())) or "none"))
    print(f"FAIL: stats {args.log} not ordered" if not ordered else f"PASS: stats {args.log}")
    return 0 if ordered else 1


def compare_sequences(a, b, tolerance):
    n = min(len(a), len(b))
    for index in range(n):
        key_a = a[index][1:4]
        key_b = b[index][1:4]
        if key_a != key_b:
            print(f"first difference at event {index}:")
            for offset in range(max(0, index - 3), min(len(a), index + 4)):
                print(f"  A[{offset}] {a[offset]}")
            for offset in range(max(0, index - 3), min(len(b), index + 4)):
                print(f"  B[{offset}] {b[offset]}")
            return 1
    if len(a) != len(b):
        print(f"sequence length differs: A={len(a)} B={len(b)}")
        index = n
        for offset in range(max(0, index - 3), min(len(a), index + 3)):
            print(f"  A[{offset}] {a[offset]}")
        for offset in range(max(0, index - 3), min(len(b), index + 3)):
            print(f"  B[{offset}] {b[offset]}")
        return 1

    deltas = [b[index][0] - a[index][0] for index in range(n)]
    buckets = Counter()
    for delta in deltas:
        magnitude = abs(delta)
        if magnitude == 0:
            buckets["0"] += 1
        elif magnitude <= 7:
            buckets["1..7"] += 1
        elif magnitude <= 70:
            buckets["8..70"] += 1
        elif magnitude <= 700:
            buckets["71..700"] += 1
        elif magnitude <= 7000:
            buckets["701..7000"] += 1
        elif magnitude <= 70000:
            buckets["7001..70000"] += 1
        else:
            buckets[">70000"] += 1
    print(f"events: {n}")
    if deltas:
        print(f"time delta (B-A): min={min(deltas)} max={max(deltas)} mean={sum(deltas) / len(deltas):.3f}")
    print("histogram: " + ", ".join(f"{key}={buckets[key]}" for key in
                                    ("0", "1..7", "8..70", "71..700", "701..7000",
                                     "7001..70000", ">70000") if buckets[key]))
    outside = [(index, delta) for index, delta in enumerate(deltas) if abs(delta) > tolerance]
    if outside:
        index, delta = outside[0]
        print(f"FAIL: compare {outside.__len__()} events outside tolerance {tolerance}; "
              f"first at event {index} delta {delta}")
        return 1
    print(f"PASS: compare events={n} tolerance={tolerance}")
    return 0


def command_compare(args):
    a, _frames_a, _end_a = load_events(args.a)
    b, _frames_b, _end_b = load_events(args.b)
    if not a or not b:
        print(f"FAIL: compare {args.a} {args.b} empty log")
        return 1
    return compare_sequences(a, b, args.tolerance_mclk)


def count_events(path, from_frame=None, to_frame=None, who=None, kind=None):
    total = 0
    for time, event_kind, port, value, source, frame in load_events(path)[0]:
        if kind and event_kind != kind:
            continue
        if who and source != who:
            continue
        if from_frame is not None and (frame is None or frame < from_frame):
            continue
        if to_frame is not None and (frame is None or frame > to_frame):
            continue
        total += 1
    return total


def command_count(args):
    total = count_events(args.log, args.from_frame, args.to_frame, args.who, args.kind)
    print(total)
    return 0


def read_wav(path):
    data = Path(path).read_bytes()
    if len(data) < 44 or data[0:4] != b"RIFF" or data[8:12] != b"WAVE":
        raise ValueError("not a RIFF/WAVE file")
    pos = 12
    fmt = None
    payload = None
    while pos + 8 <= len(data):
        chunk = data[pos:pos + 4]
        size = struct.unpack_from("<I", data, pos + 4)[0]
        body = data[pos + 8:pos + 8 + size]
        if chunk == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", body, 0)
        elif chunk == b"data":
            payload = body
        pos += 8 + size + (size & 1)
    if fmt is None or payload is None:
        raise ValueError("missing fmt or data chunk")
    audio_format, channels, rate, _byte_rate, _align, bits = fmt
    return audio_format, channels, rate, bits, payload


def command_wav(args):
    try:
        audio_format, channels, rate, bits, payload = read_wav(args.wav)
    except (OSError, ValueError) as error:
        print(f"FAIL: wav {args.wav}: {error}")
        return 1
    samples = len(payload) // (channels * bits // 8)
    mclk_per_frame = args.mclk_per_frame
    if args.log:
        _events, frames, end_time = load_events(args.log)
        total_frames = frame_count(frames)
        if end_time and total_frames:
            mclk_per_frame = end_time / total_frames
    elif args.frames:
        total_frames = args.frames
    else:
        total_frames = 0
    expected = total_frames * rate * mclk_per_frame / MCLK_PER_SECOND if total_frames else 0
    print(f"wav: {args.wav}")
    print(f"format={audio_format} channels={channels} rate={rate} bits={bits} samples={samples} "
          f"frames={total_frames} expected={expected:.3f}")
    if audio_format != 1 or channels != 2 or bits != 16 or rate != 48000:
        print("FAIL: wav format")
        return 1
    if total_frames and abs(samples - expected) > expected / total_frames + 0.5:
        print(f"FAIL: wav length {samples} outside one frame of {expected:.3f}")
        return 1
    print(f"PASS: wav samples={samples}")
    return 0


def command_z80ram(args):
    rom = Path(args.rom).read_bytes()
    ram = Path(args.z80ram).read_bytes()
    offset = args.offset
    size = args.size
    if offset + size > len(rom):
        print(f"FAIL: z80ram ROM range {offset:#x}+{size:#x} out of range")
        return 1
    if size > len(ram):
        print(f"FAIL: z80ram dump too short ({len(ram)} bytes)")
        return 1
    expected = hashlib.sha1(rom[offset:offset + size]).hexdigest()
    actual = hashlib.sha1(ram[:size]).hexdigest()
    equal = expected == actual
    print(f"z80ram frame={args.frame} offset={offset:#x} size={size} "
          f"sha1={actual} expected={expected} equal={'yes' if equal else 'no'}")
    return 0 if equal else 1


def read_hashes(path):
    frames = {}
    with open(path, "r", encoding="utf-8") as source:
        for line in source:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            fields = line.split()
            if len(fields) != len(HASH_COLUMNS) + 1:
                raise ValueError(f"{path}: bad hashes line")
            frames[int(fields[0])] = tuple(value.lower() for value in fields[1:])
    return frames


def compare_hashes(reference, run):
    a = read_hashes(Path(reference) / "hashes.txt")
    b = read_hashes(Path(run) / "hashes.txt")
    common = sorted(set(a) & set(b))
    if not common:
        return False, "no frames in common"
    for index, column in enumerate(HASH_COLUMNS):
        for frame in common:
            if a[frame][index] != b[frame][index]:
                return False, f"{column} differs at frame {frame}"
    if len(a) != len(b):
        return False, f"frame count differs reference={len(a)} run={len(b)}"
    return True, f"frames={len(common)}"


def command_check_run(args):
    ok = True
    movie_frames = 0
    for line in Path(args.movie_file).read_text(encoding="utf-8").splitlines():
        if line.startswith("# frames:"):
            movie_frames = int(line.split(":")[1].strip())
            break
    events, frames, end_time = load_events(args.log)
    if not events:
        print(f"FAIL: check-ref-sound {args.movie} write log is empty")
        return 1
    all_times = log_times(args.log)
    ordered = all(a <= b for a, b in zip(all_times, all_times[1:]))
    print(f"log: events={len(events)} frames={frame_count(frames)} ordered={'yes' if ordered else 'no'} "
          f"first={events[0][0]} last={events[-1][0]} end={end_time}")
    if not ordered:
        print(f"FAIL: check-ref-sound {args.movie} write log is not time-ordered")
        ok = False

    try:
        same, detail = compare_hashes(args.reference, args.run)
    except (OSError, ValueError) as error:
        same, detail = False, str(error)
    print(f"hashes: {'equal' if same else 'DIFFER'} {detail}")
    if not same:
        print(f"FAIL: check-ref-sound {args.movie} hashes {detail}")
        ok = False

    try:
        audio_format, channels, rate, bits, payload = read_wav(args.wav)
        samples = len(payload) // (channels * bits // 8)
        total_frames = movie_frames or frame_count(frames)
        mclk_per_frame = end_time / total_frames if end_time and total_frames else DEFAULT_MCLK_PER_FRAME
        expected = total_frames * rate * mclk_per_frame / MCLK_PER_SECOND
        wav_ok = (audio_format == 1 and channels == 2 and bits == 16 and rate == 48000
                  and abs(samples - expected) <= expected / total_frames + 0.5)
        print(f"wav: rate={rate} channels={channels} bits={bits} samples={samples} "
              f"expected={expected:.3f} one_frame={expected / total_frames:.3f}")
    except (OSError, ValueError, ZeroDivisionError) as error:
        wav_ok = False
        print(f"wav: FAIL {error}")
    if not wav_ok:
        print(f"FAIL: check-ref-sound {args.movie} wav length")
        ok = False

    try:
        rom = Path(args.rom).read_bytes()
        ram = Path(args.z80ram).read_bytes()
        expected = hashlib.sha1(rom[args.z80ram_offset:args.z80ram_offset + args.z80ram_size]).hexdigest()
        actual = hashlib.sha1(ram[:args.z80ram_size]).hexdigest()
        ram_ok = expected == actual
        print(f"z80ram: frame={args.z80ram_frame} size={args.z80ram_size} sha1={actual} "
              f"expected={expected} equal={'yes' if ram_ok else 'no'}")
    except OSError as error:
        ram_ok = False
        print(f"z80ram: FAIL {error}")
    if not ram_ok:
        print(f"FAIL: check-ref-sound {args.movie} z80 ram dump")
        ok = False

    for label, path in (("trace", args.z80trace), ("trace-dac", args.z80trace_dac)):
        times = []
        try:
            with open(path, "r", encoding="utf-8") as source:
                for line in source:
                    line = line.strip()
                    if not line or line.startswith("#"):
                        continue
                    times.append(int(line.split()[0]))
        except (OSError, ValueError) as error:
            print(f"{label}: FAIL {error}")
            ok = False
            continue
        ordered = all(a <= b for a, b in zip(times, times[1:]))
        print(f"{label}: lines={len(times)} ordered={'yes' if ordered else 'no'} "
              f"first={times[0] if times else '-'} last={times[-1] if times else '-'}")
        if not times or not ordered:
            print(f"FAIL: check-ref-sound {args.movie} z80 {label}")
            ok = False

    bus_times = []
    capped = False
    try:
        with open(args.bus, "r", encoding="utf-8") as source:
            for line in source:
                line = line.strip()
                if not line or line.startswith("#"):
                    continue
                fields = line.split()
                if fields[0] == "capped":
                    capped = True
                    continue
                bus_times.append(int(fields[0]))
    except OSError as error:
        print(f"bus: FAIL {error}")
        ok = False
    bus_ordered = all(a <= b for a, b in zip(bus_times, bus_times[1:]))
    print(f"bus: lines={len(bus_times)} ordered={'yes' if bus_ordered else 'no'} capped={'yes' if capped else 'no'}")
    if not bus_times or not bus_ordered:
        print(f"FAIL: check-ref-sound {args.movie} bus log")
        ok = False

    if args.movie == "level1":
        def m68k_count(from_frame, to_frame):
            return count_events(args.log, from_frame, to_frame, "m68k", "ym")
        total = m68k_count(0, 798)
        p0 = 0
        p1 = 0
        for time, kind, port, value, who, frame in events:
            if kind == "ym" and who == "m68k" and frame is not None and frame <= 798:
                if port in (0, 1):
                    p0 += 1
                else:
                    p1 += 1
        print(f"level1 m68k ym writes frames 0-798: {total} (doc 5402: part0 {p0} vs 3372, "
              f"part1 {p1} vs 2030); all sources: {count_events(args.log, 0, 798, None, 'ym')}")
        if not 5200 <= total <= 5600:
            print(f"FAIL: check-ref-sound {args.movie} m68k ym count {total} far from 5402")
            ok = False

    if not ok:
        print(f"FAIL: check-ref-sound {args.movie}")
        return 1
    print(f"PASS: check-ref-sound {args.movie}")
    return 0


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)

    stats = sub.add_parser("stats", help="per-frame, per-register and per-source statistics")
    stats.add_argument("log")
    stats.set_defaults(func=command_stats)

    compare = sub.add_parser("compare", help="compare two logs")
    compare.add_argument("a")
    compare.add_argument("b")
    compare.add_argument("--tolerance-mclk", type=int, default=0)
    compare.set_defaults(func=command_compare)

    count = sub.add_parser("count", help="count events in a frame range")
    count.add_argument("log")
    count.add_argument("--from-frame", type=int, default=None)
    count.add_argument("--to-frame", type=int, default=None)
    count.add_argument("--who", choices=("m68k", "z80"), default=None)
    count.add_argument("--kind", choices=("ym", "psg"), default=None)
    count.set_defaults(func=command_count)

    wav = sub.add_parser("wav", help="check a WAV length against the frame count")
    wav.add_argument("wav")
    wav.add_argument("--log", default=None)
    wav.add_argument("--frames", type=int, default=0)
    wav.add_argument("--mclk-per-frame", type=int, default=DEFAULT_MCLK_PER_FRAME)
    wav.set_defaults(func=command_wav)

    z80ram = sub.add_parser("z80ram", help="compare a Z80 RAM dump with a ROM range by hash")
    z80ram.add_argument("z80ram")
    z80ram.add_argument("--rom", required=True)
    z80ram.add_argument("--offset", type=parse_int, required=True)
    z80ram.add_argument("--size", type=parse_int, required=True)
    z80ram.add_argument("--frame", type=int, default=0)
    z80ram.set_defaults(func=command_z80ram)

    check = sub.add_parser("check-run", help="run every check for one ref-sound movie")
    check.add_argument("--movie", required=True)
    check.add_argument("--movie-file", required=True)
    check.add_argument("--run", required=True)
    check.add_argument("--reference", required=True)
    check.add_argument("--log", required=True)
    check.add_argument("--wav", required=True)
    check.add_argument("--bus", required=True)
    check.add_argument("--z80ram", required=True)
    check.add_argument("--z80ram-frame", type=int, required=True)
    check.add_argument("--z80ram-offset", type=parse_int, required=True)
    check.add_argument("--z80ram-size", type=parse_int, required=True)
    check.add_argument("--z80trace", required=True)
    check.add_argument("--z80trace-dac", required=True)
    check.add_argument("--rom", required=True)
    check.set_defaults(func=command_check_run)

    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
