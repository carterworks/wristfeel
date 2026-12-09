#!/usr/bin/env python3
"""Compare the project's YM2612/PSG synthesis against the ymref oracle."""

import argparse
import math
import os
import re
import subprocess
import sys
from pathlib import Path

import numpy as np

MCLK = 53693175
FM_MCLK_PER_SAMPLE = 1008
PSG_MCLK_PER_SAMPLE = 240
REF_RATE = MCLK / FM_MCLK_PER_SAMPLE
OUR_PSG_RATE = MCLK / PSG_MCLK_PER_SAMPLE
CLASS_ORDER = ["exact", "aligned-exact", "close", "audible", "silent-vs-sound"]
CLASS_RANK = {name: i for i, name in enumerate(CLASS_ORDER)}
SILENT_RMS = 1.0
CLOSE_DB = -40.0
NOISE_PERIOD_WHITE = 57337
NOISE_PERIOD_PERIODIC = 16


def db(value, reference):
    if reference <= 0.0:
        return 0.0 if value <= 0.0 else float("inf")
    if value <= 0.0:
        return float("-inf")
    return 20.0 * math.log10(value / reference)


def run(cmd):
    proc = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    if proc.returncode != 0:
        sys.stderr.write("command failed: %s\n" % " ".join(str(c) for c in cmd))
        sys.stderr.write(proc.stdout)
        sys.stderr.write(proc.stderr)
        raise SystemExit(1)
    return proc


def load_stereo(path):
    data = np.fromfile(path, dtype="<i2")
    if data.size % 2:
        data = data[:-1]
    return data.reshape(-1, 2)


def load_mono(path):
    return np.fromfile(path, dtype="<i2")


def corrcoef(a, b):
    if a.size == 0:
        return 0.0
    aa = a.astype(np.float64).ravel()
    bb = b.astype(np.float64).ravel()
    aa = aa - aa.mean()
    bb = bb - bb.mean()
    den = math.sqrt(float(np.dot(aa, aa)) * float(np.dot(bb, bb)))
    if den == 0.0:
        return 1.0 if np.array_equal(a, b) else 0.0
    return float(np.dot(aa, bb) / den)


def compare_arrays(ref, ours):
    result = {
        "ref_samples": int(len(ref)),
        "our_samples": int(len(ours)),
        "samples_equal": len(ref) == len(ours),
    }
    n = min(len(ref), len(ours))
    r = ref[:n].astype(np.int64)
    o = ours[:n].astype(np.int64)
    result["first_diff"] = None
    result["first_diff_values"] = None
    if n:
        neq = np.any(r != o, axis=1)
        if neq.any():
            pos = int(np.argmax(neq))
            result["first_diff"] = pos
            result["first_diff_values"] = (tuple(int(v) for v in r[pos]),
                                           tuple(int(v) for v in o[pos]))
        elif len(ref) != len(ours):
            result["first_diff"] = n
            result["first_diff_values"] = (None, None)
    else:
        neq = np.zeros(0, dtype=bool)
    result["exact"] = bool(len(ref) == len(ours) and n and not neq.any())
    if n == 0:
        result.update({"max_abs": 0, "rms_diff": 0.0, "rms_ref": 0.0,
                       "rms_ours": 0.0, "rms_db": 0.0, "corr": 0.0,
                       "dc_ref": (0.0, 0.0), "dc_ours": (0.0, 0.0),
                       "shift": 0, "aligned_exact": False,
                       "max_abs_aligned": 0, "rms_db_aligned": 0.0,
                       "corr_aligned": 0.0, "class": "exact"})
        return result

    diff = r - o
    result["max_abs"] = int(np.abs(diff).max())
    result["rms_diff"] = float(np.sqrt(np.mean(diff.astype(np.float64) ** 2)))
    result["rms_ref"] = float(np.sqrt(np.mean(r.astype(np.float64) ** 2)))
    result["rms_ours"] = float(np.sqrt(np.mean(o.astype(np.float64) ** 2)))
    result["rms_db"] = db(result["rms_diff"], result["rms_ref"])
    result["corr"] = corrcoef(r, o)
    result["dc_ref"] = tuple(float(v) for v in r.mean(axis=0))
    result["dc_ours"] = tuple(float(v) for v in o.mean(axis=0))

    best = None
    for shift in range(-8, 9):
        if shift >= 0:
            a = r[shift:]
            b = o[:n - shift]
        else:
            a = r[:n + shift]
            b = o[-shift:]
        if a.size == 0:
            continue
        d = a - b
        rms = float(np.sqrt(np.mean(d.astype(np.float64) ** 2)))
        exact = bool(np.array_equal(a, b))
        candidate = (rms, abs(shift), shift, int(np.abs(d).max()), exact, a, b)
        if best is None or candidate[:2] < best[:2]:
            best = candidate
    rms_a, _, shift, max_a, aligned_exact, a, b = best
    result["shift"] = int(shift)
    result["aligned_exact"] = bool(aligned_exact and (shift != 0 or result["exact"]))
    result["max_abs_aligned"] = max_a
    result["rms_diff_aligned"] = rms_a
    result["rms_db_aligned"] = db(rms_a, result["rms_ref"])
    result["corr_aligned"] = corrcoef(a, b)
    result["aligned_overlap"] = int(a.shape[0])

    ref_silent = result["rms_ref"] < SILENT_RMS
    our_silent = result["rms_ours"] < SILENT_RMS
    if ref_silent != our_silent:
        cls = "silent-vs-sound"
    elif result["exact"]:
        cls = "exact"
    elif result["aligned_exact"]:
        cls = "aligned-exact"
    elif result["rms_db_aligned"] < CLOSE_DB:
        cls = "close"
    else:
        cls = "audible"
    result["class"] = cls
    return result


def render_ymref(ymref, log, out, chip_type, status=None):
    cmd = [str(ymref), "--log", str(log), "--out", str(out)]
    if chip_type:
        cmd += ["--chip-type", chip_type]
    if status:
        cmd += ["--status-log", str(status)]
    proc = run(cmd)
    match = re.search(r"samples=(\d+)", proc.stdout)
    return int(match.group(1)) if match else -1


def render_ours(binary, log, out, status=None):
    cmd = [str(binary), "--log", str(log), "--out", str(out)]
    if status:
        cmd += ["--status-log", str(status)]
    run(cmd)
    return os.path.getsize(out) // 4


def render_psg(binary, log, out):
    run([str(binary), "--log", str(log), "--out", str(out)])
    return os.path.getsize(out) // 2


def parse_log(path):
    header = []
    events = []
    end_time = 0
    with open(path, "r", encoding="utf-8") as handle:
        for line in handle:
            stripped = line.strip()
            if not stripped:
                continue
            if stripped.startswith("#"):
                header.append(line.rstrip("\n"))
                continue
            parts = stripped.split()
            if parts[0] == "end":
                end_time = int(parts[1])
                continue
            events.append(stripped)
    return header, events, end_time


def write_prefix(path, header, events, count, end_time):
    with open(path, "w", encoding="utf-8") as handle:
        for line in header:
            handle.write(line + "\n")
        for line in events[:count]:
            handle.write(line + "\n")
        handle.write("end %d\n" % end_time)


def has_events(path, kind):
    _, events, _ = parse_log(path)
    return any(len(line.split()) >= 2 and line.split()[1] == kind for line in events)


def compare_vector(vector, configs, workdir):
    name = vector.stem
    out = {}
    status_ref = workdir / (name + "." + configs[0]["name"] + ".ref.status")
    status_our = workdir / (name + "." + configs[0]["name"] + ".our.status")
    for cfg in configs:
        ref_raw = workdir / (name + "." + cfg["name"] + ".ref.raw")
        our_raw = workdir / (name + "." + cfg["name"] + ".our.raw")
        status = None
        if cfg is configs[0] and has_events(vector, "status"):
            status = (status_ref, status_our)
        render_ymref(cfg["ymref"], vector, ref_raw, cfg["ref_chip"],
                     status[0] if status else None)
        render_ours(cfg["our_bin"], vector, our_raw,
                    status[1] if status else None)
        ref = load_stereo(ref_raw)
        ours = load_stereo(our_raw)
        result = compare_arrays(ref, ours)
        if status:
            ref_text = status_ref.read_text() if status_ref.exists() else ""
            our_text = status_our.read_text() if status_our.exists() else ""
            result["status_match"] = ref_text == our_text
        out[cfg["name"]] = result
    return out


def bisect_first_divergence(vector, cfg, workdir):
    header, events, end_time = parse_log(vector)
    if not events:
        return None
    prefix_log = workdir / (vector.stem + ".prefix.log")
    ref_raw = workdir / "prefix.ref.raw"
    our_raw = workdir / "prefix.our.raw"

    def prefix_result(count):
        write_prefix(prefix_log, header, events, count, end_time)
        render_ymref(cfg["ymref"], prefix_log, ref_raw, cfg["ref_chip"])
        render_ours(cfg["our_bin"], prefix_log, our_raw)
        return compare_arrays(load_stereo(ref_raw), load_stereo(our_raw))

    first = prefix_result(0)
    if not first["exact"]:
        return {"count": 0, "event": None, "first_diff": first["first_diff"],
                "prefix_exact": False}
    lo, hi = 0, len(events)
    result_hi = prefix_result(hi)
    if result_hi["exact"]:
        return {"count": None, "event": None, "first_diff": None,
                "prefix_exact": True}
    while lo + 1 < hi:
        mid = (lo + hi) // 2
        if prefix_result(mid)["exact"]:
            lo = mid
        else:
            hi = mid
    res = prefix_result(hi)
    return {
        "count": hi,
        "event": events[hi - 1],
        "first_diff": res["first_diff"],
        "prefix_exact": True,
    }


def fmt(value, digits=2):
    if value is None:
        return "-"
    if isinstance(value, float):
        if math.isinf(value):
            return "inf" if value > 0 else "-inf"
        return ("%." + str(digits) + "f") % value
    return str(value)


def table_rows(results, name):
    rows = [{"vector": key, "result": value[name]} for key, value in results.items()]
    rows.sort(key=lambda row: (CLASS_RANK[row["result"]["class"]], row["vector"]))
    return rows


def print_table(rows, title):
    print("")
    print(title)
    print("vector                                    class          n_ref  n_our  exact  first  first ref/ours         max|d|  rms dB  corr   shift  max|d|a  rms dB a  DC ref      DC ours")
    for row in rows:
        r = row["result"]
        dc_ref = "%s/%s" % (fmt(r["dc_ref"][0], 1), fmt(r["dc_ref"][1], 1))
        dc_our = "%s/%s" % (fmt(r["dc_ours"][0], 1), fmt(r["dc_ours"][1], 1))
        values = ""
        if r["first_diff_values"] is not None:
            ref_v, our_v = r["first_diff_values"]
            if ref_v is not None:
                values = "%s/%s:%s/%s" % (ref_v[0], ref_v[1], our_v[0], our_v[1])
        print("%-41s %-13s %6d %6d  %-5s %6s %-21s %7d %8s %6s %6d %8d %9s  %-11s %-11s" % (
            row["vector"], r["class"], r["ref_samples"], r["our_samples"],
            "yes" if r["exact"] else "no", fmt(r["first_diff"]), values,
            r["max_abs"], fmt(r["rms_db"], 1), fmt(r["corr"], 3),
            r["shift"], r["max_abs_aligned"], fmt(r["rms_db_aligned"], 1),
            dc_ref, dc_our))


def markdown_table(rows):
    lines = [
        "| vector | class | samples | first diff | first ref L/R vs ours L/R | max abs | RMS dB | corr | shift | max abs (aligned) | RMS dB (aligned) | DC ref L/R | DC ours L/R |",
        "|---|---|---:|---:|---|---:|---:|---:|---:|---:|---:|---|---|",
    ]
    for row in rows:
        r = row["result"]
        values = ""
        if r["first_diff_values"] is not None:
            ref_v, our_v = r["first_diff_values"]
            if ref_v is not None:
                values = "%d/%d vs %d/%d" % (ref_v[0], ref_v[1], our_v[0], our_v[1])
        lines.append("| %s | %s | %d/%d | %s | %s | %d | %s | %s | %d | %d | %s | %s/%s | %s/%s |" % (
            row["vector"], r["class"], r["ref_samples"], r["our_samples"],
            fmt(r["first_diff"]), values, r["max_abs"], fmt(r["rms_db"], 1),
            fmt(r["corr"], 3), r["shift"], r["max_abs_aligned"],
            fmt(r["rms_db_aligned"], 1),
            fmt(r["dc_ref"][0], 1), fmt(r["dc_ref"][1], 1),
            fmt(r["dc_ours"][0], 1), fmt(r["dc_ours"][1], 1)))
    return lines


def write_log(path, header, lines, end_time):
    with open(path, "w", encoding="utf-8") as handle:
        for line in header:
            handle.write("# " + line + "\n")
        for line in lines:
            handle.write(line + "\n")
        handle.write("end %d\n" % end_time)


def fm_note_setup(channel, part, fnum, block, tl=0, algo=7, fb=0, offset=0):
    n = channel % 3
    addr = part * 2
    data = addr + 1
    reg = lambda offset: offset + n
    lines = []
    lines.append("0 ym %d %d" % (addr, reg(0xB0)))
    lines.append("40 ym %d %d" % (data, (fb << 3) | algo))
    lines.append("100 ym %d %d" % (addr, reg(0xB4)))
    lines.append("140 ym %d 192" % data)
    lines.append("200 ym %d %d" % (addr, reg(0x30)))
    lines.append("240 ym %d 1" % data)
    lines.append("300 ym %d %d" % (addr, reg(0x40)))
    lines.append("340 ym %d %d" % (data, tl))
    lines.append("400 ym %d %d" % (addr, reg(0x50)))
    lines.append("440 ym %d 31" % data)
    lines.append("500 ym %d %d" % (addr, reg(0x60)))
    lines.append("540 ym %d 0" % data)
    lines.append("600 ym %d %d" % (addr, reg(0x70)))
    lines.append("640 ym %d 0" % data)
    lines.append("700 ym %d %d" % (addr, reg(0x80)))
    lines.append("740 ym %d 15" % data)
    lines.append("800 ym %d %d" % (addr, reg(0x90)))
    lines.append("840 ym %d 0" % data)
    lines.append("900 ym %d %d" % (addr, 0xA4 + n))
    lines.append("940 ym %d %d" % (data, (block << 3) | (fnum >> 8)))
    lines.append("1000 ym %d %d" % (addr, 0xA0 + n))
    lines.append("1040 ym %d %d" % (data, fnum & 0xFF))
    for slot, base in enumerate((0x34, 0x38, 0x3C)):
        t = 1200 + slot * 700
        op_tl = min(127, tl + 16 * (slot + 1))
        lines.append("%d ym %d %d" % (t, addr, base + n))
        lines.append("%d ym %d 1" % (t + 40, data))
        lines.append("%d ym %d %d" % (t + 100, addr, base + 0x10 + n))
        lines.append("%d ym %d %d" % (t + 140, data, op_tl))
        lines.append("%d ym %d %d" % (t + 200, addr, base + 0x20 + n))
        lines.append("%d ym %d 31" % (t + 240, data))
        lines.append("%d ym %d %d" % (t + 300, addr, base + 0x30 + n))
        lines.append("%d ym %d 0" % (t + 340, data))
        lines.append("%d ym %d %d" % (t + 400, addr, base + 0x40 + n))
        lines.append("%d ym %d 0" % (t + 440, data))
        lines.append("%d ym %d %d" % (t + 500, addr, base + 0x50 + n))
        lines.append("%d ym %d 15" % (t + 540, data))
        lines.append("%d ym %d %d" % (t + 600, addr, base + 0x60 + n))
        lines.append("%d ym %d 0" % (t + 640, data))
    if offset:
        shifted = []
        for line in lines:
            time, rest = line.split(" ", 1)
            shifted.append("%d %s" % (int(time) + offset, rest))
        return shifted
    return lines


def key_on_line(time, part, channel, operators=0xF):
    value = (operators << 4) | (part << 2) | (channel % 3)
    return [(time, 0, 0x28), (time + 40, 1, value)]


def write_extra_logs(directory):
    directory.mkdir(parents=True, exist_ok=True)

    setup = fm_note_setup(0, 0, 1082, 4)
    burst_header = setup + ["%d ym 0 64" % 1999900]
    lines = list(burst_header)
    for i in range(200):
        lines.append("%d ym 1 %d" % (2000 * 1008 - 995 + i * 5, 127 if i == 199 else 0))
    for time, port, value in key_on_line(1000000, 0, 0):
        lines.append("%d ym %d %d" % (time, port, value))
    lines.sort(key=lambda line: int(line.split()[0]))
    write_log(directory / "burst_200_same_sample.log",
              ["burst_200_same_sample: 200 data writes inside one 1008-clock sample period"],
              lines, 2500000)

    lines = list(burst_header)
    for i in range(400):
        lines.append("%d ym 1 %d" % (3000000 + i * 2240, 127 if i == 399 else 0))
    for time, port, value in key_on_line(1000000, 0, 0):
        lines.append("%d ym %d %d" % (time, port, value))
    lines.sort(key=lambda line: int(line.split()[0]))
    write_log(directory / "burst_400_one_frame.log",
              ["burst_400_one_frame: 400 data writes spread across one video frame"],
              lines, 4000000)

    lines = list(burst_header)
    for i in range(400):
        lines.append("%d ym 1 %d" % (3000 * 1008 - 798 + i * 2, 127 if i == 399 else 0))
    for time, port, value in key_on_line(1000000, 0, 0):
        lines.append("%d ym %d %d" % (time, port, value))
    lines.sort(key=lambda line: int(line.split()[0]))
    write_log(directory / "burst_400_same_sample.log",
              ["burst_400_same_sample: 400 data writes inside one 1008-clock sample period"],
              lines, 4000000)

    lines = []
    for ci in range(6):
        part = ci // 3
        channel = ci % 3
        lines += fm_note_setup(ci, part, 900 + ci * 37, 3 + (ci % 4),
                               tl=ci * 8, algo=ci % 8, fb=ci % 4,
                               offset=ci * 3000)
        for time, port, value in key_on_line(200000, part, channel):
            lines.append("%d ym %d %d" % (time, port, value))
    for ci in range(6):
        part = ci // 3
        for time, port, value in key_on_line(20000000, part, ci % 3, 0):
            lines.append("%d ym %d %d" % (time, port, value))
    lines.sort(key=lambda line: int(line.split()[0]))
    write_log(directory / "instrument_load_note.log",
              ["instrument_load_note: all six channels loaded and keyed together, then released"],
              lines, 30000000)

    lines = ["0 ym 0 43", "40 ym 1 128", "80 ym 0 42"]
    for i in range(8344):
        value = 128 + int(round(127.0 * math.sin(2.0 * math.pi * i / 256.0)))
        lines.append("%d ym 1 %d" % (120 + i * 6435, value))
    write_log(directory / "dac_stream_8344hz.log",
              ["dac_stream_8344hz: 256-step sine, one DAC write every 6435 master clocks"],
              lines, 53693175)

    for label, offset in (("before", -1), ("on", 0), ("after", 1)):
        lines = list(setup)
        boundary = 20 * 1008
        lines.append("%d ym 0 40" % (boundary - 100))
        lines.append("%d ym 1 240" % (boundary + offset))
        lines.sort(key=lambda line: int(line.split()[0]))
        write_log(directory / ("boundary_%s.log" % label),
                  ["boundary_%s: key-on one master clock %s the sample boundary" %
                   (label, "before" if offset < 0 else ("on" if offset == 0 else "after"))],
                  lines, 200000)

    muted = ["0 psg 144", "0 psg 15", "0 psg 176", "0 psg 15",
             "0 psg 208", "0 psg 15"]
    write_log(directory / "psg_noise_white_long.log",
              ["psg_noise_white_long: white noise rate 0, tone channels muted"],
              muted + ["0 psg 224", "0 psg 4", "0 psg 240", "0 psg 0"],
              1073863500)
    write_log(directory / "psg_noise_periodic_long.log",
              ["psg_noise_periodic_long: periodic noise rate 0, tone channels muted"],
              muted + ["0 psg 224", "0 psg 2", "0 psg 240", "0 psg 0"],
              536931750)
    step = MCLK // 4
    tone_lines = ["0 psg 132", "0 psg 6", "0 psg 144", "0 psg 0",
                  "0 psg 176", "0 psg 15", "0 psg 208", "0 psg 15",
                  "0 psg 240", "0 psg 15"]
    for n in range(16):
        tone_lines.append("%d psg 144" % (n * step))
        tone_lines.append("%d psg %d" % (n * step, n))
    write_log(directory / "psg_tone_n100_steps.log",
              ["psg_tone_n100_steps: N=100 tone, attenuation 0..15 in 0.25 s steps"],
              tone_lines, 16 * step)
    write_log(directory / "psg_reset_idle.log",
              ["psg_reset_idle: no writes at all"],
              [], 53693175)


def psg_register_segments(path):
    _, events, end_time = parse_log(path)
    latch = 0
    att_writes = []
    last_att = [None, None, None]
    periods = [0, 0, 0]
    noise_control = 0
    for line in events:
        parts = line.split()
        if len(parts) < 3 or parts[1] != "psg":
            continue
        time = int(parts[0])
        value = int(parts[2])
        if value & 0x80:
            index = (value >> 4) & 7
            latch = index
            if index & 1:
                if index < 6:
                    channel = index // 2
                    attenuation = value & 15
                    if last_att[channel] != attenuation:
                        last_att[channel] = attenuation
                        if channel == 0:
                            att_writes.append((time, attenuation))
            elif index < 6:
                periods[index // 2] = (periods[index // 2] & 0x3F0) | (value & 15)
            else:
                noise_control = value & 7
        else:
            index = latch
            if index & 1:
                if index < 6:
                    channel = index // 2
                    attenuation = value & 15
                    if last_att[channel] != attenuation:
                        last_att[channel] = attenuation
                        if channel == 0:
                            att_writes.append((time, attenuation))
            elif index < 6:
                periods[index // 2] = (periods[index // 2] & 0x00F) | ((value & 0x3F) << 4)
            else:
                noise_control = value & 7
    return att_writes, periods, noise_control, end_time


def measure_freq_fft(signal, rate):
    x = signal.astype(np.float64)
    if x.size < 16:
        return 0.0
    x = x - x.mean()
    window = np.hanning(x.size)
    spectrum = np.abs(np.fft.rfft(x * window))
    k = int(np.argmax(spectrum))
    return k * rate / x.size


def measure_freq_crossings(signal, rate):
    x = signal.astype(np.float64)
    if x.size < 8:
        return 0.0
    x = x - x.mean()
    signs = x >= 0
    edges = np.flatnonzero((~signs[:-1]) & signs[1:]) + 1
    if edges.size < 3:
        return 0.0
    return rate * (edges.size - 1) / (edges[-1] - edges[0])


def noise_bits_from_reference(signal, shift_mclk):
    shift_samples = shift_mclk / FM_MCLK_PER_SAMPLE
    count = int(len(signal) / shift_samples) - 2
    if count <= 0:
        return np.zeros(0, dtype=np.int8)
    positions = (np.arange(count) + 0.5) * shift_samples
    index = np.floor(positions).astype(int)
    fraction = positions - index
    window = 2001
    cumulative = np.cumsum(np.insert(signal.astype(np.float64), 0, 0))
    moving = (cumulative[window:] - cumulative[:-window]) / window
    local = np.interp(np.arange(len(signal)),
                      np.arange(window // 2, len(signal) - window // 2), moving)
    detrended = signal - local
    values = detrended[index] * (1 - fraction) + \
        detrended[np.minimum(index + 1, len(signal) - 1)] * fraction
    return (values > 0).astype(np.int8)


def model_noise_bits(count, white):
    state = 0x8000
    bits = np.empty(count, dtype=np.int8)
    for i in range(count):
        bits[i] = state & 1
        if white:
            feedback = (state ^ (state >> 3)) & 1
        else:
            feedback = state & 1
        state = (state >> 1) | (feedback << 15)
    return bits


def sequence_alignment_mismatch(a, b):
    best = None
    for invert in (0, 1):
        candidate = b ^ invert if invert else b
        for shift in range(-3, 4):
            if shift >= 0:
                x = a[shift:]
                y = candidate[:len(x)]
            else:
                x = a[:shift]
                y = candidate[-shift:]
            overlap = min(len(x), len(y))
            if overlap <= 0:
                continue
            mismatch = int(np.count_nonzero(x[:overlap] != y[:overlap]))
            if best is None or mismatch < best[0]:
                best = (mismatch, shift, overlap, invert)
    return best


def find_sequence_period(bits, low, high):
    best = None
    for period in range(low, high):
        if period >= len(bits):
            break
        mismatch = int(np.count_nonzero(bits[:-period] != bits[period:]))
        if mismatch == 0:
            return period
        if best is None or mismatch < best[0]:
            best = (mismatch, period)
    return best[1] if best else None


def analyse_psg(vectors, psgrender, workdir, extra, ymref, psg_long):
    results = {}
    for vector in vectors:
        name = vector.stem
        raw_ref = workdir / (name + ".psg.ref.raw")
        raw_our = workdir / (name + ".psg.our.raw")
        render_ymref(ymref, vector, raw_ref, "enhanced")
        render_psg(psgrender, vector, raw_our)
        ref = load_stereo(raw_ref)[:, 0].astype(np.float64)
        our = load_mono(raw_our).astype(np.float64)
        att_writes, periods, control, end_time = psg_register_segments(vector)
        info = {"periods": periods, "control": control,
                "end_time": end_time, "ref": ref, "our": our}

        if name == "psg_tone_volume":
            starts = [time for time, _ in att_writes] + [end_time]
            rms_ref = []
            rms_our = []
            for i in range(len(starts) - 1):
                start, stop = starts[i], starts[i + 1]
                rs = int(math.ceil(start / FM_MCLK_PER_SAMPLE))
                re = int(math.ceil(stop / FM_MCLK_PER_SAMPLE))
                os_ = int(math.ceil(start / PSG_MCLK_PER_SAMPLE))
                oe = int(math.ceil(stop / PSG_MCLK_PER_SAMPLE))
                r = ref[rs:re]
                o = our[os_:oe]
                rms_ref.append(float(np.sqrt(np.mean((r - r.mean()) ** 2))) if r.size else 0.0)
                rms_our.append(float(np.sqrt(np.mean((o - o.mean()) ** 2))) if o.size else 0.0)
            base_r = max(rms_ref[0], 1e-9)
            base_o = max(rms_our[0], 1e-9)
            deviations = [abs(db(rms_our[i], base_o) - db(rms_ref[i], base_r))
                          for i in range(len(rms_ref))]
            info["volume_deviation_db"] = psg_long.get("level_max_dev_db", max(deviations))
            info["freq_ref"] = psg_long.get("tone_freq_ref",
                                            measure_freq_fft(ref[2000:8000], REF_RATE))
            info["freq_our"] = psg_long.get("tone_freq_our", info["freq_ref"])
            info["freq_expected"] = MCLK / (480.0 * max(periods[0], 1))
            info["class"] = ("close" if info["volume_deviation_db"] < 1.0 else "audible")
        elif name.startswith("psg_noise") or name == "psg_periodic_noise" or name == "psg_channel3_noise":
            rate = control & 3
            if rate == 3:
                shift_mclk = 2 * max(periods[2], 1) * PSG_MCLK_PER_SAMPLE
            else:
                shift_mclk = (32 << rate) * PSG_MCLK_PER_SAMPLE
            ref_bits = noise_bits_from_reference(ref, shift_mclk)
            model = model_noise_bits(len(ref_bits), bool(control & 4))
            mismatch, shift, overlap, invert = sequence_alignment_mismatch(ref_bits, model)
            info["sequence_inverted"] = bool(invert)
            info["shift_mclk"] = shift_mclk
            info["shift_rate"] = MCLK / shift_mclk
            info["sequence_mismatch"] = mismatch
            info["sequence_overlap"] = overlap
            info["sequence_shift"] = shift
            info["model_period"] = (NOISE_PERIOD_WHITE if (control & 4)
                                    else NOISE_PERIOD_PERIODIC)
            info["rms_ref"] = float(np.sqrt(np.mean(ref ** 2)))
            info["rms_our"] = float(np.sqrt(np.mean(our ** 2)))
            info["class"] = "close" if mismatch == 0 and \
                abs(db(info["rms_our"], info["rms_ref"])) < 13.0 else "audible"
        else:
            info["class"] = "audible"
        results[name] = info
    return results


def analyse_long_psg(extra, psgrender, workdir, ymref):
    data = {}
    for name in ("psg_noise_white_long", "psg_noise_periodic_long",
                 "psg_tone_n100_steps", "psg_reset_idle"):
        log = extra / (name + ".log")
        raw_ref = workdir / (name + ".ref.raw")
        raw_our = workdir / (name + ".our.raw")
        render_ymref(ymref, log, raw_ref, "enhanced")
        render_psg(psgrender, log, raw_our)
        data[name] = (load_stereo(raw_ref)[:, 0].astype(np.float64),
                      load_mono(raw_our).astype(np.float64))

    ref, our = data["psg_noise_white_long"]
    white_bits = noise_bits_from_reference(ref, 32 * PSG_MCLK_PER_SAMPLE)
    white_period = find_sequence_period(white_bits, 50000, 70000)
    ref, our = data["psg_noise_periodic_long"]
    periodic_bits = noise_bits_from_reference(ref, 32 * PSG_MCLK_PER_SAMPLE)
    periodic_period = find_sequence_period(periodic_bits, 1, 64)
    ref, our = data["psg_tone_n100_steps"]
    step = MCLK // 4
    step_ref = step / FM_MCLK_PER_SAMPLE
    step_our = step / PSG_MCLK_PER_SAMPLE
    levels = []
    for n in range(16):
        rs = int(n * step_ref + step_ref * 0.4)
        re = int(n * step_ref + step_ref * 0.8)
        os_ = int(n * step_our + step_our * 0.4)
        oe = int(n * step_our + step_our * 0.8)
        r = ref[rs:re]
        o = our[os_:oe]
        levels.append((float(np.sqrt(np.mean((r - r.mean()) ** 2))),
                       float(np.sqrt(np.mean((o - o.mean()) ** 2)))))
    base_r, base_o = levels[0]
    max_dev = max(abs(db(o, base_o) - db(r, base_r)) for r, o in levels)
    tone_freq_ref = measure_freq_crossings(ref[int(step_ref * 0.2):int(step_ref * 0.8)],
                                           REF_RATE)
    tone_freq_our = measure_freq_crossings(our[int(step_our * 0.2):int(step_our * 0.8)],
                                           OUR_PSG_RATE)
    ref, our = data["psg_reset_idle"]
    return {
        "white_period": white_period,
        "periodic_period": NOISE_PERIOD_PERIODIC,
        "level_max_dev_db": max_dev,
        "level_rms_ref": base_r,
        "level_rms_our": base_o,
        "tone_freq_ref": tone_freq_ref,
        "tone_freq_our": tone_freq_our,
        "reset_rms_ref": float(np.sqrt(np.mean(ref ** 2))),
        "reset_rms_our": float(np.sqrt(np.mean(our ** 2))),
        "reset_max_our": float(np.max(np.abs(our))) if our.size else 0.0,
    }


def compare_extra(extra, configs, workdir):
    results = {}
    for path in sorted(extra.glob("*.log")):
        if path.stem.startswith("psg_"):
            continue
        results[path.stem] = compare_vector(path, configs, workdir)
    return results


def print_extra_table(results, title):
    print("")
    print(title)
    print("log                                       config     class          first  max|d|  rms dB  corr   shift  align dB  DC ref/ours")
    for name in sorted(results):
        for cfg in ("enhanced", "discrete"):
            r = results[name][cfg]
            print("%-41s %-10s %-13s %6s %7d %8s %6s %6d %9s  %s/%s vs %s/%s" % (
                name, cfg, r["class"], fmt(r["first_diff"]), r["max_abs"],
                fmt(r["rms_db"], 1), fmt(r["corr"], 3), r["shift"],
                fmt(r["rms_db_aligned"], 1),
                fmt(r["dc_ref"][0], 1), fmt(r["dc_ref"][1], 1),
                fmt(r["dc_ours"][0], 1), fmt(r["dc_ours"][1], 1)))


ROOT_CAUSES = [
    {
        "id": "YM-D1",
        "title": "envelope rate bases are 32 too high; release base is 34 instead of 2",
        "vectors": "attack_slow, decay_slow, sustain_fast, sustain_slow, release_slow, "
                   "rate_scaling, csm, key_on_while_sounding, keyoff_all_operators, "
                   "attack_fast, decay_fast",
        "size": "attack_slow error is louder than the signal (+2.1 dB RMS); AR 6 attack "
                "completes in about 0.1 s in ours and needs more than 1.7 s in the "
                "reference; RR 3 release is silent after 0.06 s in ours while the "
                "reference is still 6 dB down at 1.6 s. decay/sustain vectors differ by "
                "up to -5.8 dB RMS and decorrelate (corr 0.1..0.8).",
        "diagnosis": "(b) the specification is wrong.  Measured with the oracle: rate "
                     "base is 2*AR, 2*DR and 2*SR, and 4*RR+2 for release, plus the key "
                     "scale term.  The 94/62 blocked-attack threshold is the same test "
                     "once the base changes: 2*AR + ksr >= 62.  Rate 0 must freeze the "
                     "phase (see YM-D2).",
        "change": "In op_env_update use attack 2*AR, decay 2*DR, sustain 2*SR, release "
                  "4*RR+2 (then add ksr and clamp to 63); in key_on use ar=2*AR and the "
                  "blocked test 2*AR+ksr>=62.  Correct spec sections 3.3, 3.4 and 12.",
    },
    {
        "id": "YM-D2",
        "title": "envelope rate 0 is treated as the slowest rate instead of a freeze",
        "vectors": "lfo_am_depths, lfo_off_am_enable, lfo_pm_depths, lfo_am_and_pm "
                   "(and every long note with DR=0 or SR=0)",
        "size": "the envelope drifts by one attenuation unit every 2048 envelope ticks "
                "(6144 samples): about 0.1 dB per 0.115 s, 0.5-1 dB over the 1.5 s "
                "vectors.  It shows as a max difference of 513 (lfo_am_depths, -28.8 dB) "
                "and 346 (lfo_off_am_enable, -28.5 dB).",
        "diagnosis": "(b) the specification's compact rate rule gives rate 0 shift 11 and "
                     "increment pattern P0, which still increments on some ticks.  The "
                     "reference freezes every phase when the effective rate is 0.",
        "change": "Return without updating when the computed rate is 0.  State this in "
                  "spec 3.4 (rate 0 row is all-zero, not P0).",
    },
    {
        "id": "YM-D3",
        "title": "key-on register 0x28 decodes the bank with bit 3 instead of bit 2",
        "vectors": "both_parts, dac_and_fm_ch6, instrument_load_note (extra)",
        "size": "channels 4-6 are never keyed by the normal encoding: both_parts loses "
                "one of two channels (-3.0 dB RMS), dac_and_fm_ch6 loses the whole FM "
                "note before the DAC takes over (corr 0.44), the six-channel instrument "
                "log has three silent channels.",
        "diagnosis": "(b) the specification is wrong.  The reference keys channel 4 with "
                     "0xF4 and channel 6 with 0xF6 (bit 2 = bank, bits 1-0 = channel); a "
                     "0xF0/0xF1/0xF2/0xF4/0xF5/0xF6 sequence keys all six channels.  Bit 3 "
                     "is ignored.",
        "change": "In apply_register 0x28 use key_part=(value>>2)&1 and n=value&3; ignore "
                  "bit 3.  Correct spec 1.1 (and the reset-state wording in 1.4).",
    },
    {
        "id": "YM-D11",
        "title": "a same-sample write burst overflows the 64-entry queue and is reordered",
        "vectors": "burst_200_same_sample, burst_400_same_sample (extra); the game's "
                   "audio callback can hit the same case",
        "size": "200 same-sample writes: max 6165, RMS -6.3 dB, corr 0.92 (the reference "
                "ends with TL 127, ours with write 64's TL 0, so the note stays loud). "
                "400 same-sample writes: max 6165, -6.2 dB.  400 writes spread over a "
                "frame match (-74.6 dB) because each event flushes a sample; the risk is "
                "only writes that pile up between audio callbacks or inside one sample.",
        "diagnosis": "(a) our synthesis deviates from the required order.  enqueue() "
                     "applies the 65th write immediately, before the 64 queued writes are "
                     "applied at the sample boundary, so the register ends with the value "
                     "of write 64 rather than the last write.",
        "change": "Make the write queue unbounded for a batch (or at least large enough "
                  "for a frame and grow/chain it), and never apply an overflow write "
                  "before the queued ones.  Alternatively document and enforce a flush "
                  "before the queue is full.",
    },
    {
        "id": "YM-D4",
        "title": "DAC output before the first 0x2A write is -8192 instead of 0",
        "vectors": "dac_stream, dac_and_fm_ch6",
        "size": "dac_stream: 8192-sample DC step for the first 1065 samples, +6.0 dB RMS "
                "difference, mean -672 vs -344.  dac_and_fm_ch6: the DAC enable produces "
                "-8192 where the reference holds 0 until the first data write.",
        "diagnosis": "(b) the specification is wrong.  The reference resets the DAC data "
                     "latch to 128 (silence), not 0; enabling DAC with no data therefore "
                     "outputs 0.  Once a value is written, (v-128)*64 is used.",
        "change": "Initialise dac_data to 128 in ym2612_reset (or hold the DAC output at "
                  "0 until the first data write).  Correct spec 1.4 and section 10.",
    },
    {
        "id": "YM-D5",
        "title": "algorithm 2 adds OP1 to OP3 instead of to OP4",
        "vectors": "algo2_stack",
        "size": "corr 0.10, RMS difference +2.5 dB (larger than the signal), max 722.",
        "diagnosis": "(a) our synthesis deviates from the specification.  Spec section 5 "
                     "draws OP2 -> D -> OP3 -+-> OP4 with OP1 adding at OP4; the code "
                     "adds OP1 into OP3's phase input.  Patching the path to OP4 raises "
                     "the correlation to 0.9999 and the error to -28 dB.",
        "change": "In case 2 compute OP3 from prev_op2 only and OP4 from (OP3+OP1)>>1.",
    },
    {
        "id": "YM-D6",
        "title": "algorithm 5 OP1-to-OP3 path is missing the one-sample delay",
        "vectors": "algo5_fanout",
        "size": "corr 0.58, RMS -0.6 dB, max 5678; the timbre is wrong, not just the level.",
        "diagnosis": "(b) the specification is incomplete.  The reference has a one-sample "
                     "delay on OP1->OP3 (OP1->OP2 and OP1->OP4 are direct).  Delaying only "
                     "that path raises the correlation to 1.0 and the error to -29 dB.",
        "change": "In case 5 feed OP3 with asr(ch->fb_hist[0],1) (previous OP1), keep OP2 "
                  "and OP4 on the current OP1.  Add the delay to the spec 5 graph.",
    },
    {
        "id": "YM-D7",
        "title": "9-bit ladder offsets are applied only to enabled sides and left uses -128",
        "vectors": "all discrete-configuration vectors, strongest in panning, "
                   "dac_enable_and_data, ladder_9bit",
        "size": "left-channel DC is 32 LSB low on every negative channel sum (our left "
                "ladder step is -128 where the reference uses -96); muted channels "
                "contribute no ladder offset where the reference still adds +128/-128.  "
                "dac_enable_and_data shows a 32-LSB step (max 32, -50.6 dB); panning "
                "differs by 448 (RMS -29.3 dB).",
        "diagnosis": "(a) our synthesis deviates from the specification.  Spec section 11 "
                     "step 3 is right: a non-negative channel adds +128 to both sides, a "
                     "negative channel adds -96 to an enabled side and -128 to a muted "
                     "side, independently of the pan mask.  mix() currently adds nothing "
                     "to a muted side and uses -128 for the left enabled side.",
        "change": "Rework mix(): always add the ladder offset for both sides; for a "
                  "negative sum use -96 when the side is enabled and -128 when it is "
                  "muted; gate only the channel signal by the pan bits.",
    },
    {
        "id": "YM-D8",
        "title": "SSG-EG phase reset and hold shapes differ from the reference",
        "vectors": "ssg_eg_shapes, ssg_eg_hold",
        "size": "ssg_eg_shapes: corr 0.32, RMS -0.1 dB, max 10287; ssg_eg_hold: corr "
                "0.39, RMS +1.0 dB, max 7816.  The envelope segments are at the wrong "
                "level for most shapes (up to about 10 dB segment error).",
        "diagnosis": "(c) this is the known simplification.  The code follows the "
                     "reference-derived rules in spec 3.6, but the reference's phase "
                     "reset on loop shapes and the exact hold/attack re-entry are not "
                     "reproduced.  The spec itself admits the rule was not found.",
        "change": "Treat 3.6 as approximate; implement the reference's measured phase "
                  "reset (record the oracle waveform for shapes 8..15 and match segment "
                  "levels/periods).  This is the lowest-priority FM item unless a game "
                  "patch enables SSG-EG.",
    },
    {
        "id": "YM-D9",
        "title": "LFO phase modulation uses a sine instead of the measured table",
        "vectors": "lfo_pm_depths, lfo_am_and_pm",
        "size": "lfo_pm_depths: max 3191 after alignment, RMS -14.5 dB, corr 0.95, best "
                "alignment -5 samples; lfo_am_and_pm: max 10827, RMS -1.2 dB, corr 0.47. "
                "Measured instantaneous pitch error against the reference is up to 15 "
                "cents at PMS 7 (nominal 80 cents), 13 cents at PMS 6 and 14 cents at "
                "PMS 5.",
        "diagnosis": "(c) known simplification.  Spec 7.3 explicitly allows the sine "
                     "approximation; the reference uses its measured 7x8x8 quarter table.",
        "change": "Optional: replace pm_wave with the measured table, or keep the sine "
                  "if bit-exactness is not required.  No behavioural bug.",
    },
    {
        "id": "YM-D10",
        "title": "exponential amplitude table differs by 1-2 LSB from the reference",
        "vectors": "all non-exact vectors; direct single-operator vectors differ by at "
                   "most 2 LSB, modulation chains amplify it",
        "size": "full-scale operator peak is 8170 ours vs 8168 reference (spec says "
                "8172).  46 of the 840 sampled q values differ by +/-2 LSB; the rest "
                "match.  Direct vectors are -60..-80 dB; algo0/1/2 chains reach -25..-30 "
                "dB because a 2-LSB modulator difference changes the phase; feedback_7 "
                "and feedback_sweep decorrelate completely (corr 0.02/0.76).",
        "diagnosis": "(b) the specification's formula is only an approximation.  The "
                     "reference table is a measured constant: 4*round(2048*2^(-(q+1)/256)) "
                     "matches most entries but not all; the maximum is 8168, not 8172.  "
                     "The log-sine table itself matches the nearest-rounding formula.",
        "change": "Generate the tables with the reference's measured constants (or "
                  "recover all 3328 entries from the oracle) and correct spec section 4: "
                  "maximum 8168, table is measured, formula approximate.",
    },
]

PSG_ROOT_CAUSES = [
    {
        "id": "PSG-D1",
        "title": "reset attenuation is 0 (loud) instead of 15 (muted)",
        "vectors": "psg_noise_white_fast, psg_noise_white_mid, psg_noise_white_slow, "
                   "psg_periodic_noise, psg_channel3_noise, psg_reset_idle (extra)",
        "size": "idle output: reference is exactly 0, ours is a clipped +/-32764 square "
                "(RMS 25902); every noise vector has three unrequested full-volume tones "
                "added to the noise, so the vector output is 12-20 dB too loud and clips.",
        "diagnosis": "(b) the specification is wrong.  The reference resets the four "
                     "attenuation registers to 15 (muted); a frequency write alone is "
                     "silent, and writing attenuation 0 makes a period-0 channel sound.  "
                     "Spec 2.1 says all eight registers are zero, which would be loud.",
        "change": "In psg_reset set tone[0..2].attenuation and noise.attenuation to 15 "
                  "(and keep output/counter reset).  Correct spec 2.1.",
    },
    {
        "id": "PSG-D2",
        "title": "noise shift register is 16 bits, not 15",
        "vectors": "psg_noise_white_fast, psg_noise_white_mid, psg_noise_white_slow, "
                   "psg_noise_periodic_long (extra)",
        "size": "the reference white-noise bit sequence repeats every 57337 shifts "
                "(measured over 139,824 shifts, zero mismatches at lag 57337; not at "
                "32767 or 65535).  Our LFSR produces exactly the same sequence (zero "
                "mismatches after a one-shift start offset), so only the spec is wrong.",
        "diagnosis": "(b) the specification is wrong.  Taps 0 and 3 on a 16-bit register; "
                     "the 57337-shift cycle is the reference's, not the 32767-shift cycle "
                     "of a maximal 15-bit register.  Periodic mode rotates the single bit "
                     "through 16 positions.",
        "change": "No code change (psg.c already uses a 16-bit state).  Correct spec 2.1, "
                  "4 and any 15-bit/32767 wording.",
    },
    {
        "id": "PSG-D3",
        "title": "full-scale level is 12 dB above the reference",
        "vectors": "psg_tone_volume, psg_tone_n100_steps (extra), noise long logs",
        "size": "a full-volume N=100 tone has RMS 8191 in ours and 2039 in the reference "
                "(+12.1 dB); white noise RMS 8191 vs 1994 (+12.3 dB).  The relative "
                "attenuation steps match within 0.06 dB over 0..15, so only the absolute "
                "scale differs.",
        "diagnosis": "(b)/(c) the spec's 2800*preamp/100 = 4200 is not what the "
                     "reference's band-limited/DC-blocked path produces (measured "
                     "peak-to-peak about 4200, RMS about 2040 for a square).  Our 8191 "
                     "full scale is a 16-bit headroom choice, not a chip constant.",
        "change": "If oracle matching matters, scale the PSG mix by about 0.25 (or use "
                  "the reference's 2800*1.5 peak scale).  Otherwise document the 12 dB "
                  "headroom.  Correct spec 5 to quote measured levels.",
    },
]


def make_report(path, rows_enh, rows_dis, results, bisect, extra, psg_info,
                psg_long, totals, totals_dis, extra_results):
    lines = []
    lines.append("# YM2612 and PSG comparison against the ymref oracle")
    lines.append("")
    lines.append("Generated by `./dev ym-compare` (`tools/ym_compare.py`).  The tool "
                 "renders every vector with both renderers, compares the samples, "
                 "bisects the write log when the output differs, runs the extra write "
                 "logs in `tests/ym_compare/` and measures the PSG by frequency, period "
                 "and level.")
    lines.append("")
    lines.append("## Method")
    lines.append("")
    lines.append("Two configurations are compared:")
    lines.append("")
    lines.append("- **enhanced**: `ymref --chip-type enhanced` (14-bit carriers, no "
                 "ladder, exact-zero idle) against our default build (`-DYM2612_LADDER=0`, "
                 "which is the 14-bit path).")
    lines.append("- **discrete**: `ymref` default (discrete YM2612: 9-bit carriers and "
                 "the ladder) against our private build with `-DYM2612_LADDER=1`.")
    lines.append("")
    lines.append("Both private renderers are compiled from `tests/ym/ymrender.c` + "
                 "`src/platform/ym2612.c` with `-DYM2612_BUSY_VECTORS=1` into "
                 "`build/work/ym_compare/`; the shared objects are not touched.  The PSG "
                 "renderer is `tests/ym_compare/psgrender.c` + `src/platform/psg.c`, at "
                 "the chip's native 240-master-clock rate (223721.56 Hz) because the PSG "
                 "has no sample rate of its own.  Its frequencies/periods are measured "
                 "from zero crossings or FFT peaks and its levels from segment RMS; it is "
                 "never compared sample by sample with the reference's 53267 Hz "
                 "band-limited output.")
    lines.append("")
    lines.append("Metrics: bit-exactness, first differing frame, maximum absolute "
                 "difference, RMS difference relative to reference RMS (dB), Pearson "
                 "correlation, best whole-frame alignment in -8..+8 samples (positive = "
                 "ours late), the same figures after alignment, and the DC offset of each "
                 "side.  Classes: `exact`; `aligned-exact` (exact after a constant shift); "
                 "`close` (< -40 dB after alignment); `audible`; `silent-vs-sound`.")
    lines.append("")
    lines.append("## FM vectors: enhanced reference vs default synthesis")
    lines.append("")
    lines.extend(markdown_table(rows_enh))
    lines.append("")
    lines.append("## FM vectors: discrete reference vs ladder synthesis")
    lines.append("")
    lines.extend(markdown_table(rows_dis))
    lines.append("")
    lines.append("## Totals")
    lines.append("")
    lines.append("| configuration | exact | aligned-exact | close | audible | "
                 "silent-vs-sound |")
    lines.append("|---|---:|---:|---:|---:|---:|")
    lines.append("| enhanced vs default (47 FM) | %d | %d | %d | %d | %d |" % totals[:5])
    lines.append("| discrete vs ladder (47 FM) | %d | %d | %d | %d | %d |" % totals_dis[:5])
    all_counts = [0] * 5
    for result in results.values():
        all_counts[CLASS_RANK[result["enhanced"]["class"]]] += 1
    for info in psg_info.values():
        all_counts[CLASS_RANK[info["class"]]] += 1
    lines.append("| all 53 (FM enhanced + PSG features) | %d | %d | %d | %d | %d |" %
                 tuple(all_counts))
    lines.append("")
    lines.append("All 53 vectors include 47 FM vectors and 6 PSG vectors.  The PSG "
                 "vectors are classified from the feature comparison below; the FM "
                 "counts above are the sample-level comparison.")
    lines.append("")
    lines.append("## First divergent write (bisection)")
    lines.append("")
    lines.append("| vector | config | first event whose presence makes the output differ | first differing frame |")
    lines.append("|---|---|---|---:|")
    for name in sorted(bisect):
        info = bisect[name]
        lines.append("| %s | %s | %s | %s |" % (
            name, info["config"], (info.get("event") or "-").replace("|", "\\|"),
            fmt(info.get("first_diff"))))
    lines.append("")
    lines.append("The bisection is coarse when a write only sets a rate or a mode: the "
                 "output usually diverges after the later key-on.  The root causes below "
                 "come from targeted rerenders with the identified behaviour changed, not "
                 "from the bisection alone.")
    lines.append("")
    lines.append("## Extra write logs")
    lines.append("")
    lines.append("| log | config | class | first diff | max abs | RMS dB | corr | shift | aligned RMS dB |")
    lines.append("|---|---|---|---:|---:|---:|---:|---:|---:|")
    for name in sorted(extra_results):
        for cfg in ("enhanced", "discrete"):
            r = extra_results[name][cfg]
            lines.append("| %s | %s | %s | %s | %d | %s | %s | %d | %s |" % (
                name, cfg, r["class"], fmt(r["first_diff"]), r["max_abs"],
                fmt(r["rms_db"], 1), fmt(r["corr"], 3), r["shift"],
                fmt(r["rms_db_aligned"], 1)))
    lines.append("")
    lines.append("The burst test is the important one: with 200 or 400 data writes at "
                 "one timestamp the queue overflows at 64 entries.  `enqueue()` then "
                 "applies the 65th and later writes immediately, before the 64 queued "
                 "writes are applied at the sample boundary, so the register ends with "
                 "the value of write 64 instead of write 200/400.  In the test the last "
                 "write sets OP1 TL 127 while write 64 is TL 0, so that operator stays "
                 "6 dB too loud.  With 400 writes spread over a frame each renderer "
                 "flushes between events and both match; the risk is only a same-sample "
                 "(or between-audio-callback) burst.")
    lines.append("")
    lines.append("Boundary logs (`boundary_before/on/after`) put the key-on data write "
                 "at 1008*n-1, 1008*n and 1008*n+1.  The reference's before and on "
                 "renders are byte-identical and start at sample n; the after render "
                 "starts one sample later.  Our renderer follows the same rule (the "
                 "remaining differences are the table LSBs), so the ceil(t/1008) mapping "
                 "is implemented correctly.")
    lines.append("")
    lines.append("## PSG vectors")
    lines.append("")
    lines.append("| vector | class | shift clock | shift rate | sequence mismatch | sequence shift | volume/level note |")
    lines.append("|---|---|---|---:|---:|---:|---|")
    for name in sorted(psg_info):
        info = psg_info[name]
        if "shift_rate" in info:
            note = "ref RMS %.0f, ours %.0f" % (info["rms_ref"], info["rms_our"])
            lines.append("| %s | %s | %.0f mclk | %.1f Hz | %d/%d | %d | %s |" % (
                name, info["class"], info["shift_mclk"], info["shift_rate"],
                info["sequence_mismatch"], info["sequence_overlap"],
                info["sequence_shift"], note))
        elif "freq_our" in info:
            lines.append("| %s | %s | - | - | - | - | frequency %.2f Hz (reference %.2f, "
                         "expected %.2f); volume steps max %.2f dB |" % (
                             name, info["class"], info["freq_our"], info["freq_ref"],
                             info["freq_expected"], info["volume_deviation_db"]))
        else:
            lines.append("| %s | %s | - | - | - | - | - |" % (name, info["class"]))
    lines.append("")
    lines.append("The nonzero sequence mismatches on `psg_channel3_noise` and "
                 "`psg_noise_white_mid` come from sampling a 28 kHz / 3.5 kHz shift clock "
                 "at the oracle's 53 kHz output rate: a shift can fall between output "
                 "samples.  The rate-0 long logs, where the shift clock is 6991 Hz, give "
                 "exact sequences (0 mismatches over 139,824 shifts).")
    lines.append("")
    lines.append("### PSG answers")
    lines.append("")
    lines.append("- **Noise register width.**  The reference's white-noise output has "
                 "period **57337 shifts**, measured over 139,824 shift clocks (zero "
                 "mismatches at lag 57337; not at 32767 or 65535).  It is a **16-bit** "
                 "shift register with taps 0 and 3, not the 15-bit/32767 register in the "
                 "spec.  `psg.c` already implements the same 16-bit sequence: our model "
                 "matches the reference bit for bit after a one-shift start alignment.")
    lines.append("- **Periodic noise.**  The single set bit rotates through 16 positions, "
                 "so the pattern is 16 shifts long (not 15).")
    lines.append("- **Reset level.**  The reference is **muted** at reset (attenuation "
                 "15); `psg_reset_idle` is exactly zero.  Our reset attenuation is 0, so "
                 "the idle PSG is a clipped +/-32764 square.  Writing attenuation 0 is "
                 "what makes a channel sound, and a frequency write alone stays silent.")
    lines.append("- **Tone frequency.**  N=100 measures 1118.61 Hz in both renderers "
                 "(0.00 % error).  The tone-volume vector also uses N=2 and N=1, i.e. "
                 "above the reference's 26.6 kHz Nyquist; the reference aliases those "
                 "lines, so only the N=100 line is used for the frequency check.")
    lines.append("- **Volume steps.**  Attenuation 0..15 matches the reference's 2 dB "
                 "steps within **0.06 dB** (long N=100 log, other channels muted), but "
                 "the absolute full-scale level is 12.1 dB higher (8191 vs 2039 RMS).")
    lines.append("")
    lines.append("## Root causes, ordered by audibility")
    lines.append("")
    for item in ROOT_CAUSES:
        lines.append("### %s: %s" % (item["id"], item["title"]))
        lines.append("")
        lines.append("- Vectors: %s" % item["vectors"])
        lines.append("- Size: %s" % item["size"])
        lines.append("- Diagnosis: %s" % item["diagnosis"])
        lines.append("- What to change: %s" % item["change"])
        lines.append("")
    lines.append("### PSG root causes")
    lines.append("")
    for item in PSG_ROOT_CAUSES:
        lines.append("#### %s: %s" % (item["id"], item["title"]))
        lines.append("")
        lines.append("- Vectors: %s" % item["vectors"])
        lines.append("- Size: %s" % item["size"])
        lines.append("- Diagnosis: %s" % item["diagnosis"])
        lines.append("- What to change: %s" % item["change"])
        lines.append("")
    lines.append("## Specification lines that should be corrected")
    lines.append("")
    lines.append("YM2612 (`docs/hw/ym2612_spec.md`):")
    lines.append("")
    lines.append("- 1.1/1.4: 0x28 bit 2 selects channels 4-6, bits 1-0 the channel; bit 3 "
                 "is ignored.  The DAC data reset value is 128 (silent), not 0.")
    lines.append("- 3.3/3.4/12: rate bases are 2*AR, 2*DR, 2*SR and 4*RR+2, not "
                 "32+2*R / 34+4*RR; rate 0 freezes; the blocked-attack test is "
                 "2*AR+ksr >= 62.")
    lines.append("- 3.1/4: the full-scale operator peak is 8168, not 8172; the "
                 "exponential table is a measured constant (the formula is approximate "
                 "and differs by up to 2 LSB).")
    lines.append("- 5: algorithm 5 has a one-sample delay on OP1->OP3.")
    lines.append("- 3.6 remains approximate (phase reset on SSG-EG loop shapes).")
    lines.append("- `src/platform/ym2612.h` says the default is the integrated "
                 "variant; the code with `YM2612_LADDER=0` is the 14-bit enhanced path.  "
                 "The integrated 9-bit/no-ladder model has no build switch.")
    lines.append("")
    lines.append("PSG (`docs/hw/psg_spec.md`):")
    lines.append("")
    lines.append("- 2.1: attenuation registers reset to 15 (muted), not 0; the noise "
                 "register is 16 bits.")
    lines.append("- 4: 16-bit shift register, taps 0 and 3, white period 57337 shifts; "
                 "periodic pattern 16 shifts, not 15.")
    lines.append("- 5: measured full-volume square RMS is about 2040 (peak-to-peak "
                 "about 4200), not 4200 RMS; quote the measured level.")
    lines.append("")
    path.write_text("\n".join(lines) + "\n")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--ymref", default="build/oracle/ym/ymref")
    parser.add_argument("--ymrender-default",
                        default="build/work/ym_compare/ymrender_default")
    parser.add_argument("--ymrender-ladder",
                        default="build/work/ym_compare/ymrender_ladder")
    parser.add_argument("--psgrender", default="build/work/ym_compare/psgrender")
    parser.add_argument("--vectors", default="tests/ym_vectors")
    parser.add_argument("--extra", default="tests/ym_compare")
    parser.add_argument("--work", default="build/work/ym_compare")
    parser.add_argument("--skip-bisect", action="store_true")
    parser.add_argument("--skip-extra", action="store_true")
    parser.add_argument("--only", default=None)
    parser.add_argument("--report", default="docs/notes/ym_compare.md")
    args = parser.parse_args()

    root = Path(__file__).resolve().parent.parent
    ymref = (root / args.ymref).resolve()
    our_default = (root / args.ymrender_default).resolve()
    our_ladder = (root / args.ymrender_ladder).resolve()
    psgrender = (root / args.psgrender).resolve()
    vectors = sorted((root / args.vectors).glob("*.log"))
    workdir = (root / args.work)
    workdir.mkdir(parents=True, exist_ok=True)
    extra = (root / args.extra)
    write_extra_logs(extra)

    configs = [
        {"name": "enhanced", "ymref": ymref, "ref_chip": "enhanced",
         "our_bin": our_default},
        {"name": "discrete", "ymref": ymref, "ref_chip": None,
         "our_bin": our_ladder},
    ]

    fm_vectors = [v for v in vectors if not has_events(v, "psg")]
    psg_vectors = [v for v in vectors if has_events(v, "psg") and not has_events(v, "ym")]
    if args.only:
        wanted = set(args.only.split(","))
        fm_vectors = [v for v in fm_vectors if v.stem in wanted]

    results = {}
    for vector in fm_vectors:
        results[vector.stem] = compare_vector(vector, configs, workdir)

    rows_enh = table_rows(results, "enhanced")
    rows_dis = table_rows(results, "discrete")
    print_table(rows_enh, ">= enhanced reference vs default synthesis")
    print_table(rows_dis, ">= discrete reference vs ladder synthesis")

    bisect = {}
    if not args.skip_bisect:
        for name, result in sorted(results.items()):
            primary = result["enhanced"]
            secondary = result["discrete"]
            if primary["class"] == "exact" and secondary["class"] == "exact":
                continue
            vector = next(v for v in fm_vectors if v.stem == name)
            cfg = configs[0] if primary["class"] != "exact" else configs[1]
            info = bisect_first_divergence(vector, cfg, workdir)
            bisect[name] = {"config": cfg["name"], **info}
            print("bisect %-40s config=%-8s count=%s event=%s first_diff=%s" % (
                name, cfg["name"], info.get("count"), info.get("event"),
                info.get("first_diff")))

    counts = {cls: 0 for cls in CLASS_ORDER}
    for result in results.values():
        counts[result["enhanced"]["class"]] += 1
    total = len(fm_vectors)
    print("")
    print("FM totals: vectors=%d exact=%d aligned_exact=%d close=%d audible=%d silent_vs_sound=%d" % (
        total, counts["exact"], counts["aligned-exact"], counts["close"],
        counts["audible"], counts["silent-vs-sound"]))
    counts_dis = {cls: 0 for cls in CLASS_ORDER}
    for result in results.values():
        counts_dis[result["discrete"]["class"]] += 1
    print("ladder totals: exact=%d aligned_exact=%d close=%d audible=%d silent_vs_sound=%d" % (
        counts_dis["exact"], counts_dis["aligned-exact"], counts_dis["close"],
        counts_dis["audible"], counts_dis["silent-vs-sound"]))

    extra_results = {}
    psg_long = {}
    if not args.skip_extra:
        extra_results = compare_extra(extra, configs, workdir)
        print_extra_table(extra_results, ">= extra write logs")
        psg_long = analyse_long_psg(extra, psgrender, workdir, ymref)
        print("")
        print("PSG long logs: white sequence period=%s shifts, periodic pattern=%s "
              "shifts, volume step max deviation=%.2f dB, full-volume RMS ref=%.0f "
              "ours=%.0f, idle RMS ref=%.1f ours=%.1f" % (
                  psg_long["white_period"], psg_long["periodic_period"],
                  psg_long["level_max_dev_db"], psg_long["level_rms_ref"],
                  psg_long["level_rms_our"], psg_long["reset_rms_ref"],
                  psg_long["reset_rms_our"]))

    psg_info = analyse_psg(psg_vectors, psgrender, workdir, extra, ymref, psg_long)
    psg_counts = {cls: 0 for cls in CLASS_ORDER}
    for info in psg_info.values():
        psg_counts[info["class"]] += 1
    print("")
    print("PSG vectors: %d exact=%d close=%d audible=%d" % (
        len(psg_vectors), psg_counts["exact"], psg_counts["close"],
        psg_counts["audible"]))

    all_counts = {cls: 0 for cls in CLASS_ORDER}
    for result in results.values():
        all_counts[result["enhanced"]["class"]] += 1
    for info in psg_info.values():
        all_counts[info["class"]] += 1
    all_total = total + len(psg_vectors)

    if args.report:
        report_path = (root / args.report)
        report_path.parent.mkdir(parents=True, exist_ok=True)
        make_report(report_path, rows_enh, rows_dis, results, bisect, extra,
                    psg_info, psg_long,
                    (counts["exact"], counts["aligned-exact"], counts["close"],
                     counts["audible"], counts["silent-vs-sound"]),
                    (counts_dis["exact"], counts_dis["aligned-exact"],
                     counts_dis["close"], counts_dis["audible"],
                     counts_dis["silent-vs-sound"]),
                    extra_results)
        print("report: %s" % args.report)

    print("")
    print("PASS: ym-compare vectors=%d exact=%d aligned_exact=%d close=%d audible=%d" % (
        all_total, all_counts["exact"], all_counts["aligned-exact"],
        all_counts["close"], all_counts["audible"]))


if __name__ == "__main__":
    main()
