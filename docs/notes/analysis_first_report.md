# First static-analysis report (Ristar USA/Europe, August 1994)

Superseded (2026-12-09): the first numbers below (601 functions, 10 missing instruction starts) predate jump-table recovery. Current numbers are 5125 functions with complete coverage; see docs/STATUS.md and logs/0016-game-build.log.

Scope: `tools/analyze.py` over the 2 MiB ROM, with the two committed reference
runs `build/ref/idle` and `build/ref/level1`. The analysis is recursive descent
from the vector table, the static call targets it discovers, the indirect
targets in `db/indirect.txt` and the entries in `db/entries.txt`.

Commands:

```
./dev check-analysis-unit
./dev analyze
```

The Python analysis takes **0.60 s** (measured with `time` inside the dev
shell); `./dev analyze` takes about 1.0 s including nix/make startup.

## Result

The run **FAILs** with 10 missing addresses per reference run, all of them the
same 10. There are **0 illegal decodes reached** and **0 overlaps**, so nothing
the analysis did find is misaligned or undecodable. The 10 missing addresses
are only **three real entry points**: `0044B0`, `0557B2` and `06173E`; the
other seven follow from them by fall-through.

## Full report

```
functions: 601
instructions: 13470
duplicated instructions: 1086
rom bytes: total=2097152 code=50422 vectors+header=512 unknown=2046218
rom bytes percent: code=2.4% vectors+header=0.0% unknown=97.6%
tail calls: 387
unresolved indirect sites: 4
  0162E8  jmp ($000162EC,pc,d0.w)
  0191E4  jmp ($000191E8,pc,d0.w)
  01D4E2  jmp ($0001D4E6,pc,d0.w)
  01D5DC  jmp ($0001D5E0,pc,d0.w)
external targets: 1
  008A92 -> FF9000  jmp $FFFF9000
illegal reached: 0
overlaps: 0
coverage idle: executed instruction starts=4651 found=4641 missing=10
  0044B0
  0557B2
  0557B6
  06173E
  061740
  06174A
  06174E
  061754
  06175C
  06175E
static instructions never executed in idle: 8829
return edges not after a call: 43
  004A66 004284
  004A66 FFEA70
  004A7A 004284
  004A7A FFEA70
  005060 004284
  0050D2 FFEA70
  00760C FFEA70
  007640 004284
  0152BA FFEA70
  05571A FFEA70
  0558E0 0557B2
  0558FE 0557B2
  055910 0557B2
  055924 0557B2
  055930 0557B2
  05594A 0557B2
  05595C 0557B2
  055972 0557B2
  055980 0557B2
  05598E 0557B2
  0559A4 0557B2
  0559C0 0557B2
  0559CC 0557B2
  0559E6 0557B2
  055A00 0557B2
  055A38 0557B2
  055A78 0557B2
  055A9C 0557B2
  055AE8 0557B2
  055AF8 0557B2
  ... 13 more
rte edges not at an instruction start: 1
coverage level1: executed instruction starts=9226 found=9216 missing=10
  0044B0
  0557B2
  0557B6
  06173E
  061740
  06174A
  06174E
  061754
  06175C
  06175E
static instructions never executed in level1: 4254
return edges not after a call: 36
  004A66 004284
  004A66 FFEA70
  004A7A 004284
  004A7A FFEA70
  0050D2 FFEA70
  00760C FFEA70
  05571A FFEA70
  0558E0 0557B2
  0558FE 0557B2
  055910 0557B2
  055924 0557B2
  055930 0557B2
  05594A 0557B2
  05595C 0557B2
  055972 0557B2
  05598E 0557B2
  0559A4 0557B2
  0559C0 0557B2
  0559CC 0557B2
  0559E6 0557B2
  055A38 0557B2
  055A78 0557B2
  055AE8 0557B2
  055AF8 0557B2
  055B26 055828
  055B34 0557B2
  055B46 055828
  055B4E 0557B2
  055B8A 0557B2
  055B9C 0557B2
  ... 6 more
rte edges not at an instruction start: 1
FAIL: analyze coverage idle: 10 missing; coverage level1: 10 missing
```

## The 10 missing addresses

`edges.txt` records an edge only for indirect jumps/calls, `rts`/`rte`/`rtr`
transitions and RAM execution. A static `jmp`/`jsr` to a ROM address is not an
edge, and neither is an interrupt taken to the vector target, so "no incoming
edge" below is expected for code reached that way.

| address | incoming edges in the reference run | how the reference run reached it | what would make the analysis find it |
|---|---|---|---|
| `0044B0` | none; instead 165 (idle) / 234 (level1) distinct `e 0044B0 <pc>` out-edges show its `rte` executed | level-4 H interrupt: vector `0x70` is `00FFEA70`; boot code at ROM `0x4A2`/`0x4A8` writes `jmp $44B0` into the RAM trampoline `FFEA70`, which then jumps to `0044B0` | a `db/entries.txt` entry `0044B0` (the level-4 handler). A `--segment FFEA70:...` plus an indirect edge cannot express it: `db/indirect.txt` targets must be ROM addresses |
| `0557B2` | 29 (idle) / 25 (level1) distinct `r` edges, from `0558E0`, `0558FE`, `055910`, `055924`, `055930`, ... | the handlers of the `bra.w` table at `0557B8` do `pea $000557B2` (e.g. at `0558DA`) then `rts`; the pushed address is the continuation after `jmp ($000557B8,pc,d1.w)` at `0557AE` | a `db/entries.txt` entry `0557B2`, or a general rule: an address pushed by `pea` / `move.l #imm,-(sp)` immediately before `rts` is a code entry (return-address dispatch) |
| `0557B6` | none | fall-through from `0557B2` (`move.l a2,($10,a0)` then `bra.s $000557A4`) | fixed by the `0557B2` entry |
| `06173E` | none | installed into the level-4 trampoline by the table read at ROM `0x5613E` from the long at `0x56178` (the only occurrence of `0006173E` in the ROM), selected by RAM byte `E57D`; runs as an H interrupt in frames 621-710 (see `docs/notes/ram_code.md`) | a `db/entries.txt` entry `06173E` |
| `061740` | none | fall-through from `06173E` | fixed by the `06173E` entry |
| `06174A` | none | fall-through from `061740` | fixed by the `06173E` entry |
| `06174E` | none | fall-through from `06174A` | fixed by the `06173E` entry |
| `061754` | none | fall-through from `06174E` | fixed by the `06173E` entry |
| `06175C` | none | fall-through from `061754` | fixed by the `06173E` entry |
| `06175E` | none | fall-through from `06175C`; `rte` at the end of the handler | fixed by the `06173E` entry |

`06173E`..`06175E` is one straight-line interrupt handler (a few VDP writes,
`move.w (a7)+,d0`, `rte`); all seven addresses are instruction starts once the
handler has an entry. `0557B2` is the loop continuation of the byte-code
dispatcher at `0557A4`: after a handler returns there, it stores the new
instruction pointer and branches back to `0557A4`. The dispatcher's jump table
is resolved (`db/indirect.txt` has edges from `0557AE`), but the continuation
is only ever materialised as a `pea` immediate, so recursive descent cannot see
it.

These are exactly the cases the database exists for. Adding `0044B0`,
`0557B2` and `06173E` to `db/entries.txt` (through `tools/db.py add-entry`)
would make both coverage runs complete without touching the analysis rules.
No analysis special case was added, and `db/` was not edited by this task.

## `return edges not after a call`

The reference hook emits an `r` edge whenever the previously executed opcode
word was `0x4E75` (`rts`) and the next PC differs. The analysis compares each
such target with the set of addresses directly after a `jsr`/`bsr`/`jsr (ea)`
it found. The strays are of two kinds, and both are expected:

1. **Interrupt boundaries, not returns.** `004284` is the level-6 autovector
   (ROM `0x78`) and `FFEA70` is the level-4 handler. If an `rts` happens to be
   the last instruction before an interrupt, the hook sees the vector target as
   the "next PC" and records `r`. So `004A66 -> 004284`, `004A66 -> FFEA70`,
   `0050D2 -> FFEA70`, etc. are interrupts taken right after an `rts`; the CPU
   pushed the interrupted PC, not a return address. `docs/notes/ram_code.md`
   documents the same effect for the `FFEA70` edges.
2. **Genuine "push an address, then `rts`" jumps.** The dispatcher handlers do
   `pea $000557B2` / `pea $00055828` followed by `rts`, so the return target is
   a code address that is not after any call. These are the `0557B2` and
   `055828` groups. The translator must treat the pushed address as a tail
   call/entry, which is why the analysis lists them instead of hiding them.

The one `rte` edge whose target is not a ROM instruction start is
`e 0042E8 FFEA70` in both runs: the level-1 handler at `0042E8` returns to the
RAM level-4 trampoline because the level-1 interrupt was taken while the CPU
was inside it. It is expected while no `FFEA70` segment is loaded.

## Other findings

- **Unresolved indirect sites (4).** `0162E8`, `0191E4`, `01D4E2`, `01D5DC`
  are `jmp (d8,pc,d0.w)` jump tables with no edges in `db/indirect.txt`.
  Importing their targets from a reference run, or adding a jump-table rule,
  would resolve them. They are not hit by the two reference runs in a way that
  makes their targets missing, so they are reported but do not affect PASS.
- **External target (1).** `008A92 jmp $FFFF9000` is the jump into the LZ
  block decompressed to `FF9000` (see `docs/notes/ram_code.md`). Supplying
  `--segment 0xFF9000:FILE:ram_code` was smoke-tested with a synthetic `rts`
  file: external targets drops to 0 and the instruction is added, so the
  segment feature works; there is no real segment yet because the block is
  produced at run time.
- **Duplicated instructions (1086).** Shared tails reached from more than one
  function are translated in each function by design (section 10 of
  `docs/DESIGN.md`), so this number is expected, not an overlap.
- **Decoder bugs: none found.** No reachable instruction decoded as illegal in
  either run, and the 4 unresolved sites are indexed jump tables (a database
  gap), not decoder failures.

## `used_ops.txt` (top 40 lines)

```
move 3927 2988
bcc 1568 1086
lea 704 544
moveq 689 506
rts 615 454
add 530 419
bra 472 327
jsr 460 335
tst 396 270
bsr 378 252
cmpi 316 198
btst 284 212
andi 236 179
movea 231 183
bset 213 126
addq 186 128
dbcc 178 151
bclr 177 97
clr 167 101
jmp 165 122
cmp 132 96
subq 129 99
adda 105 85
sub 101 71
movem 100 73
addi 93 57
neg 93 46
lsr 86 73
lsl 72 60
subi 63 36
nop 55 50
ext 52 39
asl 51 43
swap 49 42
and 45 28
ori 38 35
ori_sr 33 31
pea 33 33
asr 31 21
move_to_sr 30 29
```
