#!/usr/bin/env python3
"""Write the tests/ym_vectors/*.log register-write logs.

The logs are the committed test vectors; this script only lays them out so
every vector uses the same write timing conventions.  Register numbers and
values are written from the YM2612/SN76489 register map described in
docs/hw/ym2612_spec.md and docs/hw/psg_spec.md.
"""

import math
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = os.path.join(ROOT, "tests", "ym_vectors")
MS = 53693  # master clocks per millisecond, rounded down


def ms(n):
    return int(n * MS)


class Vec:
    def __init__(self, name, desc):
        self.name = name
        self.t = 0
        self.lines = ["# %s: %s" % (name, desc)]

    def at(self, t):
        assert t >= self.t, (self.name, t, self.t)
        self.t = int(t)
        return self

    def w(self, reg, val, part=0, t=None, step=100):
        if t is not None:
            self.at(t)
        self.lines.append("%d ym %d %d" % (self.t, part * 2, reg))
        self.lines.append("%d ym %d %d" % (self.t + 40, part * 2 + 1, val))
        self.t += step
        return self

    def psg(self, t, value):
        self.at(t)
        self.lines.append("%d psg %d" % (self.t, value))
        return self

    def status(self, t):
        self.at(t)
        self.lines.append("%d status" % self.t)
        return self

    def end(self, t=None):
        if t is not None:
            self.at(t)
        self.lines.append("end %d" % self.t)
        return self

    def write(self):
        path = os.path.join(OUT, self.name + ".log")
        with open(path, "w") as f:
            f.write("\n".join(self.lines) + "\n")


def op_reg(ch, idx, base):
    return base + idx * 4 + (ch % 3), (0 if ch < 3 else 1)


def patch(v, ch, ops):
    """ops is a list of four dicts in register-block order: OP1, OP3, OP2, OP4."""
    for idx, op in enumerate(ops):
        regs = {
            0x30: (op.get("dt", 0) << 4) | op.get("mul", 1),
            0x40: op.get("tl", 0),
            0x50: (op.get("ks", 0) << 6) | op.get("ar", 31),
            0x60: (0x80 if op.get("am", 0) else 0) | op.get("dr", 0),
            0x70: op.get("sr", 0),
            0x80: (op.get("sl", 0) << 4) | op.get("rr", 15),
            0x90: op.get("ssg", 0),
        }
        for base, val in regs.items():
            reg, part = op_reg(ch, idx, base)
            v.w(reg, val, part)


def freq(v, ch, block, fnum):
    reg, part = op_reg(ch, 0, 0xA0)
    v.w(reg + 4, (block << 3) | (fnum >> 8), part)
    v.w(reg, fnum & 0xFF, part)


def algo(v, ch, number, fb=0):
    reg, part = op_reg(ch, 0, 0xB0)
    v.w(reg, (fb << 3) | number, part)


def pan(v, ch, value):
    reg, part = op_reg(ch, 0, 0xB4)
    v.w(reg, value, part)


def key(v, ch, ops=0xF, on=True, t=None):
    value = (ops << 4) if on else 0
    value |= (ch % 3) | (0x04 if ch >= 3 else 0)
    v.w(0x28, value, 0, t=t)


def simple_ops(muls=(1, 2, 3, 4), tls=(0, 12, 24, 36)):
    return [dict(mul=muls[i], tl=tls[i], ar=31, dr=0, sr=0, sl=0, rr=15) for i in range(4)]


def standard(name, desc, algo_no, muls, tls, fb=0):
    v = Vec(name, desc)
    v.at(0)
    algo(v, 0, algo_no, fb)
    pan(v, 0, 0xC0)
    patch(v, 0, simple_ops(muls, tls))
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0xF, False, t=ms(650))
    v.end(ms(1000))
    v.write()


def main():
    os.makedirs(OUT, exist_ok=True)

    standard("algo0_chain", "algorithm 0 four-operator chain, one simple patch",
             0, (1, 2, 3, 4), (0, 12, 24, 36))
    standard("algo1_stack", "algorithm 1 (1+2)->3->4",
             1, (1, 2, 3, 4), (0, 12, 24, 36))
    standard("algo2_stack", "algorithm 2 (2->3), (1+3)->4",
             2, (1, 2, 3, 4), (0, 12, 24, 36))
    standard("algo3_stack", "algorithm 3 (1->2), (2+3)->4",
             3, (1, 2, 3, 4), (0, 12, 24, 36))
    standard("algo4_dual", "algorithm 4 two independent 2-operator stacks",
             4, (1, 2, 3, 4), (0, 12, 24, 36))
    standard("algo5_fanout", "algorithm 5 operator 1 modulates operators 2,3,4",
             5, (1, 2, 3, 4), (0, 12, 24, 36))
    standard("algo6_carriers", "algorithm 6 1->2 plus carriers 3 and 4",
             6, (1, 2, 3, 4), (0, 12, 24, 36))
    standard("algo7_additive", "algorithm 7 all four operators are carriers",
             7, (1, 2, 3, 4), (0, 12, 24, 36))

    for fb in (0, 1, 3, 7):
        v = Vec("feedback_%d" % fb, "algorithm 7, operator 1 self-feedback level %d" % fb)
        v.at(0)
        algo(v, 0, 7, fb)
        pan(v, 0, 0xC0)
        patch(v, 0, [dict(mul=1, tl=0, ar=31, rr=15)] + [dict(tl=127)] * 3)
        freq(v, 0, 4, 0x43A)
        key(v, 0, 0xF, True, t=ms(50))
        key(v, 0, 0xF, False, t=ms(650))
        v.end(ms(1000))
        v.write()

    v = Vec("feedback_sweep", "feedback register swept 0..7 while a note sounds")
    v.at(0)
    algo(v, 0, 7, 0)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    for fb in range(8):
        v.at(ms(100 + fb * 100))
        algo(v, 0, 7, fb)
    key(v, 0, 0xF, False, t=ms(950))
    v.end(ms(1250))
    v.write()

    v = Vec("attack_fast", "fast but unblocked attack, rate 24 with KSR 0")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=24, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0xF, False, t=ms(650))
    v.end(ms(900))
    v.write()

    v = Vec("attack_slow", "slow attack, rate 6 with KSR 0 (does not finish inside the vector)")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=6, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0xF, False, t=ms(1400))
    v.end(ms(1600))
    v.write()

    v = Vec("decay_fast", "fast decay to maximum sustain level, DR 31 SL 15")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, dr=31, sl=15, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0xF, False, t=ms(500))
    v.end(ms(700))
    v.write()

    v = Vec("decay_slow", "slow decay, DR 2 SL 15")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, dr=2, sl=15, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0xF, False, t=ms(1400))
    v.end(ms(1600))
    v.write()

    v = Vec("sustain_fast", "fast sustain drift at SL 8, SR 31")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, dr=8, sr=31, sl=8, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0xF, False, t=ms(1200))
    v.end(ms(1400))
    v.write()

    v = Vec("sustain_slow", "slow sustain drift at SL 8, SR 2")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, dr=8, sr=2, sl=8, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0xF, False, t=ms(1400))
    v.end(ms(1600))
    v.write()

    v = Vec("release_fast", "release rate 15 after key-off at 600 ms")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0xF, False, t=ms(600))
    v.end(ms(900))
    v.write()

    v = Vec("release_slow", "release rate 3 after key-off at 600 ms")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, rr=3)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0xF, False, t=ms(600))
    v.end(ms(1600))
    v.write()

    v = Vec("rate_scaling", "same envelope at KS 0 and KS 3 on two channels")
    v.at(0)
    for ch in (0, 1):
        algo(v, ch, 7)
        pan(v, ch, 0xC0)
        freq(v, ch, 5, 0x200 + ch * 0x100)
    patch(v, 0, [dict(mul=1, tl=0, ks=0, ar=10, rr=15)] + [dict(tl=127)] * 3)
    patch(v, 1, [dict(mul=1, tl=0, ks=3, ar=10, rr=15)] + [dict(tl=127)] * 3)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 1, 0xF, True, t=v.t)
    key(v, 0, 0xF, False, t=ms(1200))
    key(v, 1, 0xF, False, t=v.t)
    v.end(ms(1400))
    v.write()

    v = Vec("sustain_levels", "sustain level register swept 0,4,8,12 while decaying (DR 10)")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, dr=10, sl=0, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    reg, part = op_reg(0, 0, 0x80)
    for i, sl in enumerate((0, 4, 8, 12, 14, 15)):
        v.at(ms(100 + i * 180))
        v.w(reg, (sl << 4) | 15, part)
    key(v, 0, 0xF, False, t=ms(1250))
    v.end(ms(1500))
    v.write()

    v = Vec("total_level_steps", "total level stepped 0,16,32,48,64,96,127 on a held note")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    reg, part = op_reg(0, 0, 0x40)
    for i, tl in enumerate((0, 16, 32, 48, 64, 96, 127)):
        v.at(ms(100 + i * 160))
        v.w(reg, tl, part)
    key(v, 0, 0xF, False, t=ms(1300))
    v.end(ms(1600))
    v.write()

    v = Vec("detune_sweep", "detune value 0..7 on one operator of a held note")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    reg, part = op_reg(0, 0, 0x30)
    for dt in range(8):
        v.at(ms(100 + dt * 130))
        v.w(reg, (dt << 4) | 1, part)
    key(v, 0, 0xF, False, t=ms(1200))
    v.end(ms(1500))
    v.write()

    v = Vec("multiple_sweep", "multiple value 0..15 on one operator of a held note")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    reg, part = op_reg(0, 0, 0x30)
    for ml in range(16):
        v.at(ms(100 + ml * 80))
        v.w(reg, ml, part)
    key(v, 0, 0xF, False, t=ms(1450))
    v.end(ms(1700))
    v.write()

    v = Vec("lfo_am_depths", "LFO AM at rate 0, AMS 0..3, AM-enabled operator")
    v.at(0)
    v.w(0x22, 0x08)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, rr=15, am=1)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    for i, ams in enumerate((0, 1, 2, 3, 2, 1, 0)):
        v.at(ms(100 + i * 160))
        pan(v, 0, 0xC0 | (ams << 4))
    key(v, 0, 0xF, False, t=ms(1300))
    v.end(ms(1500))
    v.write()

    v = Vec("lfo_pm_depths", "LFO PM at rate 7, PMS 0..7 on a held note")
    v.at(0)
    v.w(0x22, 0x0F)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    for pms in range(8):
        v.at(ms(100 + pms * 140))
        pan(v, 0, 0xC0 | pms)
    key(v, 0, 0xF, False, t=ms(1250))
    v.end(ms(1500))
    v.write()

    v = Vec("lfo_am_and_pm", "LFO AM (AMS 3) and PM (PMS 7) together at rate 2")
    v.at(0)
    v.w(0x22, 0x0A)
    algo(v, 0, 7)
    pan(v, 0, 0xF7)
    patch(v, 0, [dict(mul=2, tl=0, ar=31, rr=15, am=1)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0xF, False, t=ms(1200))
    v.end(ms(1400))
    v.write()

    v = Vec("lfo_off_am_enable", "AM-enabled operator with the LFO switched off (AMS 3), then on")
    v.at(0)
    v.w(0x22, 0x00)
    algo(v, 0, 7)
    pan(v, 0, 0xF0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, rr=15, am=1)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    v.at(ms(600))
    v.w(0x22, 0x08)
    key(v, 0, 0xF, False, t=ms(1200))
    v.end(ms(1400))
    v.write()

    v = Vec("panning", "one held note panned left, right, both and muted")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    for i, p in enumerate((0x80, 0x40, 0xC0, 0x00, 0xC0)):
        v.at(ms(100 + i * 180))
        pan(v, 0, p)
    key(v, 0, 0xF, False, t=ms(1100))
    v.end(ms(1300))
    v.write()

    v = Vec("channel3_special", "3-slot special mode: four channel-3 operators take separate frequencies")
    v.at(0)
    v.w(0x27, 0x40)
    algo(v, 2, 7)
    pan(v, 2, 0xC0)
    patch(v, 2, simple_ops((1, 1, 1, 1), (0, 12, 24, 36)))
    for slot, (block, fnum) in enumerate(((4, 0x200), (4, 0x2AA), (4, 0x333), (5, 0x200))):
        v.w(0xAC, (block << 3) | (fnum >> 8))
        v.w(0xA8 + slot, fnum & 0xFF)
    key(v, 2, 0xF, True, t=ms(50))
    key(v, 2, 0xF, False, t=ms(1000))
    v.end(ms(1200))
    v.write()

    v = Vec("csm", "CSM mode: timer A overflow retriggers all channel-3 operators")
    v.at(0)
    v.w(0x24, 0x3F)
    v.w(0x25, 0x00)
    v.w(0x27, 0x85)
    algo(v, 2, 7)
    pan(v, 2, 0xC0)
    patch(v, 2, [dict(mul=1, tl=0, ar=28, dr=4, sl=4, rr=6)] + [dict(tl=127)] * 3)
    for slot, (block, fnum) in enumerate(((4, 0x200), (4, 0x200), (4, 0x200), (4, 0x200))):
        v.w(0xAC, (block << 3) | (fnum >> 8))
        if slot < 3:
            v.w(0xA8 + slot, fnum & 0xFF)
    v.end(ms(1200))
    v.write()

    v = Vec("timer_a", "timer A: period 1024 samples, flag and reset timing (status reads)")
    v.at(0)
    v.w(0x24, 0x00)
    v.w(0x25, 0x00)
    v.w(0x27, 0x05)
    v.status(32300)
    v.status(33264)
    v.status(1032192)
    v.status(1032193)
    v.w(0x27, 0x14, t=1100000)
    v.w(0x27, 0x05, t=1100200)
    v.status(1140000)
    v.status(2132928)
    v.end(2200000)
    v.write()

    v = Vec("timer_b", "timer B: period 4096 then 256 samples (status reads)")
    v.at(0)
    v.w(0x26, 0x00)
    v.w(0x27, 0x0A)
    v.status(32300)
    v.status(33264)
    v.status(4128768)
    v.status(4128769)
    v.w(0x26, 0xF0, t=4200000)
    v.w(0x27, 0x08, t=4200200)
    v.w(0x27, 0x0A, t=4201000)
    v.status(4458385)
    v.end(4500000)
    v.write()

    v = Vec("busy_flag", "busy bit lifetime after data-port writes (status reads)")
    v.at(0)
    v.w(0x30, 0x01)
    v.status(33263)
    v.status(33264)
    v.w(0x40, 0x00, t=50000)
    v.status(82655)
    v.status(82656)
    v.end(100000)
    v.write()

    v = Vec("dac_enable_and_data", "DAC enable, four data values, then disable")
    v.at(0)
    v.w(0x2B, 0x80)
    v.w(0x2A, 0x80)
    for i, val in enumerate((0xC0, 0x40, 0xE0, 0x20, 0x80)):
        v.w(0x2A, val, t=ms(50 + i * 100))
    v.w(0x2B, 0x00, t=ms(650))
    v.end(ms(900))
    v.write()

    v = Vec("dac_stream", "DAC data stream: 256-step sine at about 8 kHz")
    v.at(0)
    v.w(0x2B, 0x80)
    for i in range(256):
        value = 0x80 + int(round(64 * math.sin(2 * math.pi * i / 64.0)))
        v.w(0x2A, max(0, min(255, value)), t=ms(20) + i * 6700, step=0)
    v.end(ms(500))
    v.write()

    v = Vec("dac_and_fm_ch6", "channel 6 FM note replaced by DAC when DAC is enabled")
    v.at(0)
    algo(v, 5, 7)
    pan(v, 5, 0xC0)
    patch(v, 5, [dict(mul=1, tl=0, ar=31, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 5, 4, 0x43A)
    key(v, 5, 0xF, True, t=ms(50))
    v.w(0x2B, 0x80, t=ms(400))
    v.w(0x2A, 0xC0, t=ms(500))
    v.w(0x2A, 0x40, t=ms(800))
    v.w(0x2B, 0x00, t=ms(1100))
    v.end(ms(1400))
    v.write()

    v = Vec("key_on_while_sounding", "key-on again while the previous note is in release then sustain")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=20, dr=4, sr=2, sl=6, rr=6)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0xF, False, t=ms(400))
    key(v, 0, 0xF, True, t=ms(550))
    key(v, 0, 0xF, False, t=ms(800))
    key(v, 0, 0xF, True, t=ms(950))
    key(v, 0, 0xF, False, t=ms(1150))
    v.end(ms(1400))
    v.write()

    v = Vec("both_parts", "channel 1 on part 0 and channel 4 on part 1 sound together")
    v.at(0)
    for ch in (0, 3):
        algo(v, ch, 7)
        pan(v, ch, 0xC0)
        patch(v, ch, [dict(mul=1, tl=0, ar=31, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 4, 0x43A)
    freq(v, 3, 5, 0x200)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 3, 0xF, True, t=v.t)
    key(v, 0, 0xF, False, t=ms(800))
    key(v, 3, 0xF, False, t=v.t)
    v.end(ms(1000))
    v.write()

    v = Vec("operator_key_control", "operators keyed on and off one at a time")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, simple_ops((1, 2, 3, 4), (0, 12, 24, 36)))
    freq(v, 0, 4, 0x43A)
    for i in range(4):
        key(v, 0, 1 << i, True, t=ms(50 + i * 150))
    for i in range(4):
        key(v, 0, 1 << i, False, t=ms(750 + i * 150))
    v.end(ms(1500))
    v.write()

    v = Vec("silence_baseline", "no register writes at all; checks the idle output floor")
    v.end(ms(1000))
    v.write()

    v = Vec("psg_tone_volume", "three PSG tones and volume steps on channel 0")
    v.at(0)
    tones = ((0x84, 0x06, 0x90), (0xA2, 0x03, 0xB0), (0xC1, 0x02, 0xD0))
    for lo, hi, vol_latch in tones:
        v.psg(0, lo)
        v.psg(0, hi)
        v.psg(0, vol_latch)
        v.psg(0, 0)
    for i, vol in enumerate((0, 4, 8, 12, 15, 8, 0)):
        v.psg(ms(200 + i * 180), 0x90)
        v.psg(ms(200 + i * 180), vol)
    v.end(ms(1600))
    v.write()

    for mode, name in ((0x04, "psg_noise_white_fast"), (0x05, "psg_noise_white_mid"),
                       (0x06, "psg_noise_white_slow")):
        n = Vec(name, "PSG noise control 0x%02x, white noise, volume 0 (maximum)" % mode)
        n.psg(0, 0xE0)
        n.psg(0, mode)
        n.psg(0, 0xF0)
        n.psg(0, 0)
        n.end(ms(800))
        n.write()

    v = Vec("psg_periodic_noise", "PSG periodic noise (control 0x02), volume 0")
    v.psg(0, 0xE0)
    v.psg(0, 0x02)
    v.psg(0, 0xF0)
    v.psg(0, 0)
    v.end(ms(800))
    v.write()

    v = Vec("psg_channel3_noise", "PSG noise clocked from tone channel 3")
    v.at(0)
    v.psg(0, 0xC4)
    v.psg(0, 0x00)
    v.psg(0, 0xD0)
    v.psg(0, 0)
    v.psg(0, 0xE0)
    v.psg(0, 0x07)
    v.psg(0, 0xF0)
    v.psg(0, 0)
    v.end(ms(800))
    v.write()

    v = Vec("ladder_9bit", "low total levels expose 9-bit carrier quantisation and ladder steps")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=100, ar=31, rr=15)] + [dict(tl=127)] * 3)
    freq(v, 0, 2, 0x200)
    key(v, 0, 0xF, True, t=ms(50))
    reg, part = op_reg(0, 0, 0x40)
    for i, tl in enumerate((96, 100, 104, 108, 112, 116, 120, 124, 127)):
        v.at(ms(150 + i * 120))
        v.w(reg, tl, part)
    key(v, 0, 0xF, False, t=ms(1300))
    v.end(ms(1500))
    v.write()

    v = Vec("ssg_eg_shapes", "SSG-EG enabled, shape values 8..15 on a held note")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, dr=6, sr=4, sl=0, rr=3, ssg=8)] + [dict(tl=127)] * 3)
    freq(v, 0, 2, 0x200)
    key(v, 0, 0xF, True, t=ms(50))
    reg, part = op_reg(0, 0, 0x90)
    for i, ssg in enumerate(range(8, 16)):
        v.at(ms(150 + i * 150))
        v.w(reg, ssg, part)
    key(v, 0, 0xF, False, t=ms(1400))
    v.end(ms(1700))
    v.write()

    v = Vec("ssg_eg_hold", "SSG-EG hold and loop variants (values 9, 11, 13, 15) at low note")
    v.at(0)
    algo(v, 0, 7)
    pan(v, 0, 0xC0)
    patch(v, 0, [dict(mul=1, tl=0, ar=31, dr=8, sr=6, sl=0, rr=3, ssg=9)] + [dict(tl=127)] * 3)
    freq(v, 0, 2, 0x200)
    key(v, 0, 0xF, True, t=ms(50))
    reg, part = op_reg(0, 0, 0x90)
    for i, ssg in enumerate((9, 11, 13, 15)):
        v.at(ms(200 + i * 250))
        v.w(reg, ssg, part)
    key(v, 0, 0xF, False, t=ms(1300))
    v.end(ms(1600))
    v.write()

    v = Vec("keyoff_all_operators", "key-off with all operator bits clear after a full chord patch")
    v.at(0)
    algo(v, 0, 0, 5)
    pan(v, 0, 0xC0)
    patch(v, 0, simple_ops((1, 2, 3, 4), (0, 8, 16, 24)))
    freq(v, 0, 4, 0x43A)
    key(v, 0, 0xF, True, t=ms(50))
    key(v, 0, 0x0, False, t=ms(1000))
    v.end(ms(1300))
    v.write()

    count = len([f for f in os.listdir(OUT) if f.endswith(".log")])
    print("wrote %d logs" % count)


if __name__ == "__main__":
    sys.exit(main() or 0)
