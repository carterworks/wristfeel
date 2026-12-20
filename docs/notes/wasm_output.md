# WebAssembly output (step 2 of rust_translator.md)

## Goal

The Rust translator, running in the browser on the player's ROM, produces the
game's code as WebAssembly; the browser compiles it to native code. Nothing
ROM-derived is ever served. The ROM-free parts (the platform layer in
`src/platform`, the hand-written functions, the page) are compiled ahead of time
and published.

Accepted when a build whose translated code comes from the translator's own
WebAssembly runs the movie corpus frame for frame like the native exact build
(the same comparison `check-web-exact` makes for today's Emscripten build).

## Design

**Two modules, one ABI.** The platform layer is an Emscripten main module
(`-sMAIN_MODULE=2`); the translated game is a side module in Emscripten's
dynamic-linking ABI (a `dylink.0` section; it imports `env.memory`,
`env.__indirect_function_table`, `env.__memory_base`, `env.__table_base` and its
symbols through `GOT.mem`/`GOT.func`; WebAssembly tool-conventions,
DynamicLinking.md). The main module loads the side module from bytes at run time
(`loadWebAssemblyModule`/`dlopen` on a file the page writes into the in-memory
file system). The ABI is documented, and `emcc -sSIDE_MODULE` produces reference
modules from the same C, which is what makes the work splittable:

- **Track L (linking):** the platform as main module and the generated C, compiled
  by `emcc -sSIDE_MODULE=2`, as the side module, loaded at run time, frame-exact in
  node against the native build. This proves the ABI and the loader with a side
  module we did not write.
- **Track E (emitting):** a Rust crate that turns the translator's C into a side
  module with the same imports and exports, so it replaces emcc's side module in
  track L's harness without any other change.

**Lowering source: the generated C itself.** The translator's C emitter stays the
one source of truth. Track E compiles exactly the C subset the translator writes
(after the `INSN` macro and the `rd`/`wr` and flag helpers of `m68k.h`/`bus.h`):
labels and `goto`, blocks with `uint32_t`/`int64_t` locals, integer arithmetic and
casts, the bus and runtime calls, `musttail` returns, `if`/`while`, and refuses
anything else with an error naming the function and line (a refusal is missing
knowledge, as a trap is: rule 13). No second emitter has to be kept in step with
the first, and the C and the WebAssembly cannot disagree about what an instruction
does. Control flow: a function's labels become a `loop` with a `br_table`
dispatch on the next label first (correct for any goto graph), structured
blocks for the common forward-only shapes later, when measurement says so.
`musttail` calls become `return_call`/`return_call_indirect` (tail-call proposal,
already required by today's web build's `-mtail-call`).

**Where it runs.** The translator crate gains a WebAssembly output beside the C
output: in the browser `ristar-translate` (compiled to wasm32) returns the side
module's bytes directly. The C text exists only in memory there.

## Checks

- `check-wasm-side-emcc` (track L): main module plus emcc side module, frame for
  frame against native on the `check-web-exact` movies.
- `check-wasm-side-rust` (track E): the same with the translator's side module.
- A ROM-free check for CI: the lowering of a crafted image, run in node against the
  emcc-compiled side module of the same C, compared state for state.
