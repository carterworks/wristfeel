//! The console's hardware, as far as it is ported from C.

mod abi;
mod controllers;
mod devices;
#[cfg(target_family = "wasm")]
mod emscripten_heap;
mod frame_clock;
mod game;
mod m68k;
mod mixer;
mod psg;
mod sound;
mod vdp;
mod vdp_dma;
mod vdp_render;
mod wav;
mod ym2612;
mod z80;
