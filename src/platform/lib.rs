//! The console's hardware and what runs around it, as far as they are ported from C.

mod abi;
mod controllers;
mod devices;
#[cfg(target_family = "wasm")]
mod emscripten_heap;
mod frame_clock;
#[cfg(not(target_family = "wasm"))]
mod frame_log;
mod game;
mod hashes;
#[cfg_attr(target_family = "wasm", path = "web.rs")]
#[cfg_attr(not(target_family = "wasm"), path = "native.rs")]
mod host;
mod m68k;
mod mixer;
#[cfg(not(target_family = "wasm"))]
mod movie;
#[cfg(not(target_family = "wasm"))]
mod options;
mod psg;
mod run;
mod sound;
mod vdp;
mod vdp_dma;
mod vdp_render;
#[cfg(not(target_family = "wasm"))]
mod wav;
mod window;
mod ym2612;
mod z80;
