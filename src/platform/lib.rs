//! The console's hardware, as far as it is ported from C.

mod abi;
#[cfg(target_family = "wasm")]
mod emscripten_heap;
mod psg;
mod ym2612;
