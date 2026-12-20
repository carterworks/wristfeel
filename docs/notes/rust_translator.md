# The translator in Rust

## Why

The owner wants Ristar playable in a browser by dropping a ROM on a page, the way
a decompiled game ships its code and takes its data from the player's copy. The
translated C is generated from the ROM's code, so it can never be published; the
translation has to run on the player's machine. The Python translator cannot run
there. A Rust translator compiles both to WebAssembly (the browser runs it on the
dropped ROM) and to native programs (a desktop launcher, CI), from one source.

## Order of work

Status (2026-12-19): step 1 is done. The build runs `ristar-translate`,
`ristar-z80-translate` and `ristar-ramcode` (`mk/translator.mk`); a build from an
empty build directory gives the four exact binaries of pass-0024 byte for byte, and
the `translator` suite (`./dev test-translator`) keeps the Rust and Python outputs
equal. The Python translator stays as the reference for those checks and for the
tools that import it, until the binding step below retires it.

1. **Rust emits the same C.** A Rust port of `tools/translate.py` with
   `tools/m68k/`, `tools/z80/translate.py` with `tools/z80/`, and `tools/ramcode.py`.
   It is accepted when, for the whole ROM, every file it writes is byte for byte
   the file the Python translator writes, and the four exact binaries built from
   its output have the sha256 of the Python build. Python stays the reference
   until then and is not edited.
2. **WebAssembly output**, checked frame for frame against the native build on
   the movie corpus.
3. **The web page**: drop a ROM, translate in the browser, play; cached for the
   next visit.
4. **CI with zig**, the page hosted, a release.
5. **A desktop launcher**, later, written in Rust with Rune
   (github.com/anomalyco/rune), the owner's choice. Rune also targets the web,
   so the launcher and the web page can be one app. The launcher is its own
   crate and depends on Rune.

## One core for every tool that reads 68000 code

The decoding and the analysis are library crates (`m68k-core`, `m68k-analysis`,
`z80`), separate from the C output and the later WebAssembly output, so that
every program that reads 68000 or Z80 code uses the same ones and no two decoders
drift apart. In order, after step 1 above is proven:

1. A Python binding (PyO3/maturin, added to the dev shell) exposes the core.
   The tools that import `tools/m68k` or `tools/z80` switch to it:
   `verify_leaf.py`, `indirect_surface.py`, `liveness.py`, `callgraph.py`,
   `ram_profile.py`, `difftest_gen.py`, `check_decode.py`. The switch is accepted
   only if every verdict and output stays the same: the verifier's mutant suite,
   `test-decomp-verifier`, `check-hand-corpus`, and the same accept or reject for
   every accepted function. Then the Python decoder is retired.
2. The verifier, liveness and the other decoder-based tools move to Rust only
   when there is a reason (speed, or a change needed anyway), and each port
   reproduces the old verdicts exactly, mutant suite included. The verifier has
   been through eleven rounds of hostile review; a rewrite must not reopen what
   they closed.
3. The glue stays in Python: the test runner, `run_jobs`, the landing gate,
   `rom_scan_tree`, picture and sound comparison, the movie tools, names and the
   worklist. Porting it, if ever, is last.

So the core's public types mirror the Python ones (`Insn`, `EA`, the analysis's
functions and instructions) field for field: the binding hands them to Python
tools that today read those fields.

## Layout

`translator/` is a Cargo workspace; `cargo` runs in the dev shell
(`./dev -- cargo ...` from `translator/`) and builds into `build/cargo`.
The crates follow the Python modules, so a reviewer can read one beside the other:

| Crate | Python | Depends on |
| --- | --- | --- |
| `m68k-core` | `tools/m68k/image.py`, `decode.py`, `cycles.py` | - |
| `m68k-emit` | `tools/m68k/emit.py`, `families/` | `m68k-core` |
| `m68k-analysis` | `tools/m68k/analysis.py`, `jumptables.py`, `indirect_db.py`, `objscript.py`, `deferral.py` | `m68k-core` |
| `m68k-translate` | `tools/m68k/program.py`, `tools/translate.py` (binary `ristar-translate`) | all three |
| `z80` | `tools/z80/` (binary `ristar-z80-translate`) | - |
| `ramcode` | `tools/ramcode.py` (binary `ristar-ramcode`) | - |

## Rules for the Rust code

- AGENTS.md "Rust code" is the style and quality bar. Small crates are welcome
  where they save code (`serde_json`, `thiserror`, `rayon`, ...); every crate a
  library uses must also compile to `wasm32-unknown-unknown`.
- The libraries are pure: they take bytes and text (the ROM, the database files)
  and return bytes and text (file name to contents). Only the binaries touch the
  file system, the clock or the process. That is what lets the same library run
  in a browser.
- Output order never depends on hash order: `BTreeMap`/`BTreeSet` or sorted
  vectors wherever the Python code iterates a dict or set into its output (a
  Python dict keeps insertion order; reproduce that order, not a sorted one,
  where the Python output depends on it).
- Doc comments on every public item, other comments only why (AGENTS.md "Rust
  code"). Names follow the Python ones.
- `cargo test` holds the crate's unit tests. Parity with Python is checked by
  scripts under `tests/translator/`, which run both and compare byte for byte;
  they print `PASS:`/`FAIL:` last. They never print generated content or ROM
  bytes (AGENTS rule 15), only counts, file names and offsets.
