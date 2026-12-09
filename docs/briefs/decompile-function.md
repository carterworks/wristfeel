STATUS: not usable until tasks D2-D6 of docs/notes/verifier_design.md are done

# Worker brief: decompile function `<ADDR>` (`<SYMBOL>`)

You start with no context beyond this brief. The integrator fills `<ADDR>`, `<SYMBOL>`, `<FILE>` and `<WORKER>` before handing it out; you choose and record the sync list. Do not start while the status line above says the brief is not usable.

## Where you are and what to read

Repository: `<REPO-PATH>`. Run every command from there.

Read AGENTS.md first. Then read:

- `docs/DESIGN.md` sections 3, 5 and 6 (`struct cpu`, translated functions, timing) and section 11 (verification layers);
- `docs/notes/verifier_design.md` sections 1-5 (the contract, deferral, the verifier and the hand-out policy);
- `src/platform/m68k.h` (`struct cpu` and `INSN`) and, when D2 has landed, `src/platform/m68k_hand.h` (`SYNC`, `CHARGE` and the helpers);
- `src/game/ram_trampoline.c` (the shape and style of hand-written game code);
- the translated body of your function. It is generated; the file name is a build detail. Find it with
  `grep -n "void fn_<ADDR>" build/gen/*.c`
  and read the whole function, not only the matching line.

The commands that exist today:

- `./dev worklist-next` lists the next functions, easiest first. A row has `insns=`, `bytes=`, `callers=`, `calls=`, `indirect=`, `hardware=`, `executed=` and `shared=`.
- `./dev worklist-summary` prints the progress counts.
- `./dev -- python3 tools/worklist.py show <ADDR>` prints the ranges, callers, callees, tail calls and the status line.
- `./dev -- python3 tools/worklist.py claim <ADDR> <WORKER>` and `release <ADDR>` change the claim.

There is no `worklist-show` make target; use the `tools/worklist.py` subcommand.

## World

WORLD: GAME. You replace one function that the translator produced with hand-written C that does the same thing. The oracle is not involved and must not be: no oracle code, no oracle headers, nothing from `oracle/` in `src/`.

No interpreter in the game: the function is ordinary C. Never decode an opcode at run time and never read game code bytes as instructions.

AGENTS.md rule 1 applies to what you write: never copy ROM content (graphics, level data, sound data, tables) into the source. Reading data that lives in the ROM image through `rd8`/`rd16`/`rd32` at run time is fine.

## Files you own

- `src/game/<FILE>.c`
- `src/game/replacements.txt`, only your one line

You may not edit any other file, including other `src/game/` functions, the platform layer, check scripts, tests, Makefiles and docs. If the function cannot be decompiled without a change elsewhere, release the claim and report it instead.

Standing prohibitions:

- no git: never `git add`, `git commit`, `git checkout`, `git stash`, `git reset` or `git push`; an integrator commits your work;
- run tools only through `./dev <target>` or `./dev -- <command>`; there is no compiler outside the dev shell, and never install anything;
- run one command at a time and read its output before starting the next;
- never use more than `-j4`, never run two heavy builds at once;
- do not run `./dev build`, `./dev translate` or `./dev clean`; the build tree is shared by all workers (AGENTS.md rule 12), and the integrator builds;
- no comments in code unless they explain a non-obvious WHY (a gotcha, constraint or workaround); use clear names instead;
- never commit the ROM or anything copied from it, and keep `rom/` and `build/` out of git.

## Task

Replace exactly one translated function, `<ADDR>`, by hand-written C, and nothing else.

1. Claim it first:
   `./dev -- python3 tools/worklist.py claim <ADDR> <WORKER>`.
   If it refuses (unknown function, already replaced, already claimed), stop and report the refusal; do not pick another function.
2. Learn what it touches:
   `./dev -- python3 tools/worklist.py show <ADDR>` gives the ranges, callers, callees and tail calls. If a caller or callee has a surprising protocol (tail call, dropped return address, pushed return address), read its generated C before you write yours.
3. Read the generated body (see above) and mark its instructions:
   - the entry;
   - every instruction that can access an address from 0xA00000 to 0xDFFFFF;
   - every instruction that writes SR;
   - at least one instruction inside every loop;
   - every call, tail call and RTS (these end a lump even when they are not a `SYNC`).
4. Choose the sync points:
   - the entry is always a sync point and is not listed in `sync=`;
   - every hardware access and every SR write is a sync point;
   - every loop contains one;
   - the cost from one sync point to the next sync point, call, tail call or return is the sum of the original `INSN` costs and extras on that path, and it is at most 1120 master clocks.
   If the function writes SR, contains RTE, RTR, TRAP or STOP, is in a RAM segment, or is shared with another entry, stop: it must not have been handed out. Release the claim and report it.
5. Write `src/game/<FILE>.c`:

   ```c
   #include "m68k.h"
   #include "m68k_hand.h"
   #include "bus.h"

   void <SYMBOL>(struct cpu *c)
   {
     SYNC(0x<ADDR>);
     ...
   }
   ```

   The signature is fixed: the generated `fn_<ADDR>` becomes a musttail wrapper that calls `<SYMBOL>(c)`, so it must be `void <SYMBOL>(struct cpu *c)` with external linkage and no other entry point.
6. Add exactly one line to `src/game/replacements.txt`:
   `<ADDR> <SYMBOL> sync=<A>,<B>,...`
   List every `SYNC` address except the entry. Write `sync=` with nothing after it when the entry is the only sync point. The `sync=` field is parsed by D3; until D3 lands the current parser accepts only an address and a symbol.
7. Verify:
   `./dev verify-fn FN=<ADDR>` (PLANNED, D5).
   It does not exist until D5 is done; the status line says the brief is not usable before that. When it exists, it must end in `PASS:`.
8. If the check fails, fix the C. If you cannot, remove your line, release the claim with
   `./dev -- python3 tools/worklist.py release <ADDR>`
   and report the failing output. Do not leave a claim or a replacement line behind.

## The contract

The numbers are the same as in `docs/notes/verifier_design.md` section 2.

1. Write one function `void <name>(struct cpu *c)` in `src/game/<name>.c`, named for what it does (never `fn_` or `orig_`), and add one line `<ADDR> <name> sync=<A>,<B>,...` to `src/game/replacements.txt` listing every `SYNC` address except the entry (`sync=` empty when there is none).
   Why: the translator needs the symbol to build the wrapper, and the verifier and the rig need the declared sync points.
2. The first statement is `SYNC(0x<ADDR>);`, and the only ways to touch time are `SYNC(pc)` and `CHARGE(n)`: never write `c->cycles`, `c->pending` or `c->cycle_end`. `SYNC` and the call helpers contain a `return`, so they may appear only in the replacement's own `void` function body, never in a helper function: a helper that needs a sync point or a call returns a status, and the caller writes `if (helper(c)) return;` / `if (!helper(c)) return;`.
   Why: a direct write bypasses deferred charging and the trace, and cannot be verified; the `return` must leave the replacement itself, otherwise the abandoned instruction boundary would still run code after the sync point.
3. `SYNC(0x<pc>)` goes immediately before the code of every instruction that can access an address from 0xA00000 to 0xDFFFFF, every instruction that writes SR, and at least one instruction inside every loop.
   Why: a hardware access must see the instruction's start time, an SR write can accept an interrupt inside the instruction, and a loop without a sync can wait forever on a flag that only an interrupt can set.
4. On every path, the cost charged from one sync point to the next sync point, call, tail call or return equals the sum of the original `INSN` costs and generated extras on that path, written as `CHARGE(<sum of the INSN literals and extras in master clocks>)`, and it is at most 1120.
   Why: the cycle total at the next comparison point must match the original, and the cap keeps the deferral inside the interrupt latency of the real 68000.
5. At every `SYNC`, call, tail call, jump and return, d0-d7, a0-a7, the flags X N Z V C and all of work RAM hold exactly the values the translated code has at that instruction boundary.
   Why: these are the points at which the game, the trace and the verifier observe the CPU and memory. "Jump" means a jump to another function entry, not an internal branch.
6. Between those points, use C locals and structured control flow freely, and compute flags only when the next such point needs them.
   Why: this is what makes the result readable instead of a retyped translation.
7. Every RAM read and write stays between the same two sync points or calls as in the original, and every hardware access keeps its address, size, value and order and happens after the `SYNC` of its own instruction.
   Why: the platform reads RAM at line starts (VDP DMA) and interrupt handlers read it at arbitrary boundaries; a moved access can change what they see.
8. A call is `CHARGE(<call cost>); if (!m68k_call(c, fn_<TARGET>, <RET>)) return;` with RET exactly the address the original pushes; an indirect call uses `m68k_call_indirect(c, target, <JSR pc>, <RET>)` with the target evaluated first; if the original continues in another function after the call, follow with `__attribute__((musttail)) return fn_<OWNER>(c);`. Both helpers return 0 when the called function abandoned its return address as well as when no function owns the continuation; the `if (!...) return;` is what unwinds the replacement.
   Why: the helper reproduces the push and the resume rule, including a callee that drops its return address and the reschedule of an interrupted function. The call may appear only in the replacement's own `void` function body (rule 2), because its `return` must leave the replacement.
9. A tail call or jump to another entry is `CHARGE(...); __attribute__((musttail)) return fn_<TARGET>(c);`, an indirect jump is `__attribute__((musttail)) return m68k_jump_to(c, target, <JMP pc>);`, and an RTS is `CHARGE(<rts cost>); m68k_rts(c); return;`.
   Why: `musttail` keeps the C stack bounded as the translated code does, and the helpers set the same diagnostics as the generated code.
10. Read tables and data from ROM or RAM with `rd8`/`rd16`/`rd32` at run time; the only literals allowed are immediates, addresses and costs that appear in the original instructions.
    Why: a value folded from observed data is wrong for other inputs, and copying ROM tables into the source breaks AGENTS.md rule 1.
11. Use only `rd*`, `wr*`, `SYNC`, `CHARGE`, the `m68k_hand.h` helpers and plain C: no other platform function, no mutable static state, no I/O, no undefined behaviour (the verifier builds with UB traps at `-O0` and `-O2`).
    Why: anything else is outside the compared state, bypasses the deferral, or makes the two builds disagree.
12. Name constants and RAM addresses by meaning, and write comments only to explain a why.
    Why: the replacement must be readable; a name that says what a value is is the documentation the decompilation is for.
13. `./dev verify-fn FN=<ADDR>` must end in `PASS:`; if it cannot, remove your line, release the claim and report the failing output.
    Why: an unverified replacement is not accepted, and a check is never weakened to make a worker green.

## Worked example: 004E44

This is hand-written C for a replacement, not ROM data; it is safe to commit.

The translated function (`build/gen/gen_000.c`, `fn_004E44`): `lea $FFEA44.w,a1` (56), `movea.l #$C00004,a6` (84), `moveq #18,d7` (28), then `move.w (a1)+,(a6)` (84) and `dbf d7` (84, -14 when it loops, +14 when it expires) nineteen times, then `rts` (112). It writes the 19 VDP register words kept in RAM at FFEA44 to the VDP control port.

Sync points: the entry 004E44 and 004E50 (hardware write; loop head). Deferred: 004E48, 004E4E, 004E52, 004E56. Lumps: entry to first 004E50 168 clocks; 004E50 to 004E50 154; last 004E50 to return target 294. All below 1120.

`src/game/replacements.txt` line:

```
004E44 vdp_write_register_shadow sync=004E50
```

`src/game/vdp_write_register_shadow.c`:

```c
#include "m68k.h"
#include "m68k_hand.h"
#include "bus.h"

#define VDP_CONTROL_PORT 0x00C00004u
#define RAM_VDP_REGISTER_SHADOW 0xFFFFEA44u
#define VDP_REGISTER_COUNT 19

void vdp_write_register_shadow(struct cpu *c)
{
  SYNC(0x004E44);
  c->a[6] = VDP_CONTROL_PORT;
  m68k_flags_logic(c, VDP_REGISTER_COUNT - 1, 32);
  CHARGE(56 + 84 + 28);

  for (int sent = 0; sent < VDP_REGISTER_COUNT; sent++) {
    c->a[1] = RAM_VDP_REGISTER_SHADOW + 2 * sent;
    c->d[7] = VDP_REGISTER_COUNT - 1 - sent;
    SYNC(0x004E50);
    uint16_t register_word = rd16(RAM_VDP_REGISTER_SHADOW + 2 * sent);
    wr16(VDP_CONTROL_PORT, register_word);
    m68k_flags_logic(c, register_word, 16);
    int more = sent + 1 < VDP_REGISTER_COUNT;
    CHARGE(84 + (more ? 84 - 14 : 84 + 14));
  }

  c->a[1] = RAM_VDP_REGISTER_SHADOW + 2 * VDP_REGISTER_COUNT;
  c->d[7] = 0x0000FFFF;
  CHARGE(112);
  m68k_rts(c);
}
```

Why each line is there, for the brief (not as code comments):

- The two assignments before `SYNC(0x004E50)` are the 68000's view at the loop head: an interrupt or a frame
  snapshot can be taken there, and the verifier and the trace compare all registers at that point.
- Flags at the loop head come from the `moveq` on the first pass and from the previous `move.w` afterwards;
  `dbf` does not change flags.  That is why `m68k_flags_logic` is called before the loop and after each write.
- The write happens after the `SYNC` of its own instruction, so the VDP sees the instruction's start time.
- `CHARGE` sums the `INSN` literals of the instructions between two sync points, with the DBcc extra.
- After the loop, `a1`, `d7` (upper word zero from `moveq`, low word 0xFFFF from the expired `dbf`) and the flags
  of the last write are the outputs the verifier compares at return.

The example splits the last lump into the loop's `CHARGE` and a final `CHARGE(112)`; the verifier compares the sum at the return. `docs/notes/verifier_design.md` section 2.2 records this as an open question about rule 4.

## Checks

1. `./dev -- python3 tools/worklist.py claim <ADDR> <WORKER>` prints
   `claimed <ADDR> <WORKER> <DATE>`, and `show <ADDR>` then ends in
   `status: claimed by <WORKER> on <DATE>`.
2. `./dev verify-fn FN=<ADDR>` (PLANNED, D5) — the decisive check. It must end in
   `PASS: verify-fn FN=<ADDR> calls=<n> paths=<covered>/<total>`.
   This command does not exist yet; the status line at the top of this brief is the reason.
3. `./dev worklist-summary` before and after — the `hand_decompiled` counts must have gone up by
   exactly one function and by the function's bytes. `./dev -- python3 tools/worklist.py
   show <ADDR>` must then end in `status: replaced by <SYMBOL>`. The claim stays
   until the integrator releases it after the commit. This is context, not the decisive check.

Do not run `./dev build`; the integrator builds the game after checking your work.

## Do not weaken a check

Never delete, skip, loosen or special-case a check to make it pass, and never touch `src/game/replacements.txt` other than your own line. If the verifier or a check is wrong, release the claim and report it with the evidence. A red check with an honest report is a good outcome; a green check that no longer proves anything is not.

## Return

- the claim line from step 1 and the `show` status line;
- the last line of `./dev verify-fn FN=<ADDR>` and of the commands you ran, quoted raw;
- the `worklist-summary` lines before and after, quoted raw;
- the files you changed and the exact line you added to `src/game/replacements.txt`;
- the sync list with one line per address: what each covers (hardware access, loop head, SR write) and the lump sizes;
- anything you could not preserve exactly, any callee or caller whose behaviour surprised you, and any `OPEN:` from `docs/notes/verifier_design.md` that affected your work.
