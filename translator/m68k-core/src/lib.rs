//! The 68000 core every Ristar tool that reads 68000 code shares: the 24-bit address space
//! ([`Image`]), the instruction decoder ([`decode()`], [`format_insn`]) and the base cycle costs
//! ([`base_cost`], [`opcode_table`]).
//!
//! It is a port of `tools/m68k/image.py`, `decode.py` and `cycles.py` whose output is byte for
//! byte the Python's (`tests/translator/check_m68k_core.py`). [`Insn`] and [`EA`] mirror the
//! Python dataclasses field for field, and every Python string value (`op`, `mode`, `flow`)
//! is an enum whose `name()` gives the exact string.
//!
//! The library is pure: bytes in, values and text out, so it also builds for
//! `wasm32-unknown-unknown`.
//!
//! ```
//! use m68k_core::{Image, base_cost, decode, format_insn};
//!
//! let mut image = Image::new();
//! image.add_segment(0x1000, &[0x30, 0x3C, 0x12, 0x34], "rom")?;
//! let insn = decode(&image.flat, 0x1000);
//! assert_eq!(format_insn(&insn), "move.w #$1234, d0");
//! assert_eq!(base_cost(&insn)?, 8);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![warn(missing_docs)]

pub mod cycles;
pub mod decode;
pub mod image;
mod python;

pub use cycles::{CostError, CostErrorKind, base_cost, opcode_table};
pub use decode::{CC_NAMES, EA, Extra, ExtraValue, Flow, Insn, Mode, Op, decode, format_insn};
pub use image::{ADDRESS_MASK, ADDRESS_SPACE, Image, ImageError, ImageErrorCause, Segment, mask};
