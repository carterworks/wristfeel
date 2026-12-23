//! The console's hardware and what runs around it.

pub mod abi;
pub mod bus;
mod controllers;
pub mod cpu;
pub mod devices;
pub mod frame_clock;
#[cfg(not(target_family = "wasm"))]
mod frame_log;
#[cfg(not(target_family = "wasm"))]
mod frame_times;
mod game;
mod hashes;
#[cfg_attr(target_family = "wasm", path = "web.rs")]
#[cfg_attr(not(target_family = "wasm"), path = "native.rs")]
mod host;
#[cfg(not(target_family = "wasm"))]
mod jumps;
mod m68k;
mod mixer;
#[cfg(not(target_family = "wasm"))]
mod movie;
#[cfg(not(target_family = "wasm"))]
mod options;
pub mod places;
mod psg;
mod run;
#[cfg(not(target_family = "wasm"))]
mod session;
#[cfg(not(target_family = "wasm"))]
mod signals;
mod sound;
pub mod timing;
mod timing_exports;
#[cfg(not(target_family = "wasm"))]
mod trap_report;
mod vdp;
mod vdp_dma;
mod vdp_render;
#[cfg(not(target_family = "wasm"))]
mod wav;
#[cfg_attr(target_family = "wasm", path = "page.rs")]
pub mod window;
mod ym2612;
mod z80;
mod z80_alu;

#[cfg(not(target_family = "wasm"))]
pub use frame_times::FrameNotes;
#[cfg(not(target_family = "wasm"))]
pub use host::play;
pub use vdp_render::Picture;
