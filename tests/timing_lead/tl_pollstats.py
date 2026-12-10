"""Summary of tl_pollsplit output: per-column distribution over the polls before a frame."""
import collections
import sys

rows = []
for line in open(sys.argv[1]):
    if line.startswith("#"):
        continue
    left, vint, *cats = [x.strip() for x in line.split("|")]
    k, frame, scan, t, lead = left.split()
    lv, _, ent, _, rest = vint.split()
    rows.append([int(frame), int(lead), int(lv), int(ent), int(rest)] + [int(c) for c in cats])
max_frame = int(sys.argv[2])
min_frame = int(sys.argv[3]) if len(sys.argv) > 3 else 0
rows = [r for r in rows if min_frame <= r[0] < max_frame]
names = ["lead at poll", "lead at VINT entry", "  entry-phase rule", "  wait-loop exit + refresh",
         "opcode cost table", "MULS/MULU", "DIVU/DIVS", "irq4 entry", "VDP port / wait loop", "refresh placement"]
print(f"polls={len(rows)} (frames {min_frame}..{max_frame - 1})")
for x, name in enumerate(names):
    v = sorted(r[x + 1] for r in rows)
    mean = sum(v) / len(v)
    print(f"{name:28s} min={v[0]:5d} p10={v[len(v)//10]:5d} median={v[len(v)//2]:5d} p90={v[9*len(v)//10]:5d} max={v[-1]:5d} mean={mean:7.1f}")
lead = [r[1] for r in rows]
print("lead in [28,133]:", sum(28 <= x <= 133 for x in lead), "lead > 0:", sum(x > 0 for x in lead),
      "lead == 0:", sum(x == 0 for x in lead), "lead < 0:", sum(x < 0 for x in lead))
