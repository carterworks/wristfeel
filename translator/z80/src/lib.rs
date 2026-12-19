//! Static translation of the Z80 sound driver to C: a port of tools/z80/
//! whose decoder and analysis types mirror the Python ones field for field.

pub mod analysis;
pub mod cli;
pub mod decode;
pub mod emit;
pub mod program;
pub mod pycompat;
pub mod sha1;
pub mod translate;

pub use analysis::{
    Access, AccessClass, AccessKind, Analysis, AnalysisError, InsnMap, PortDirection, analyze,
};
pub use decode::{DecodeError, Insn, decode};
pub use emit::{EmitError, operand_byte_offsets};
pub use program::{one_lines, program_lines};
