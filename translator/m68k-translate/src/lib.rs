//! The static translator of the 68000 image to C, a byte-exact port of
//! `tools/m68k/program.py` and `tools/translate.py`
//! (`tests/translator/check_translate.py` checks it).
//!
//! The library is pure: the ROM and segment bytes, the database texts and the
//! replacements text go in; every output file's name and text, the report and
//! the Python's error messages come out. Only the binary `ristar-translate`
//! touches files. Function bodies are translated in parallel with `rayon`;
//! the output does not depend on the thread count.
//!
//! ```
//! use m68k_analysis::Db;
//! use m68k_core::Image;
//! use m68k_translate::{PcHighs, Replacements, translate};
//!
//! let mut rom = vec![0u8; 0x400];
//! for vector in (4..0x100).step_by(4) {
//!     rom[vector..vector + 4].copy_from_slice(&0x200u32.to_be_bytes());
//! }
//! rom[0x200..0x202].copy_from_slice(&[0x4E, 0x75]);
//! let image = Image::from_rom(&rom)?;
//! let translation = translate(image, &PcHighs::new(), &Replacements::new(), &Db::default())?;
//! assert_eq!(translation.game.function_files[0].name(), "gen_000.c");
//! assert!(translation.report.starts_with("functions: 1\n"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![warn(missing_docs)]

pub mod error;
pub mod metadata;
pub mod program;
pub mod replacements;
pub mod sync;
pub mod translate;

pub use error::{ErrorKind, TranslateError};
pub use metadata::{FunctionGraph, FunctionMetadata, metadata_json};
pub use program::{
    FunctionBody, HardwareAccess, InstructionCost, Program, ProgramFlow, ProgramStats,
    TranslatedBody, extra_max_cycles, hardware_access, hardware_address, writes_sr,
};
pub use replacements::{Replacement, Replacements, read_replacements, sync_points_of};
pub use sync::{MAX_LUMP_CLOCKS, validate_sync_lists};
pub use translate::{
    GeneratedFile, GeneratedTree, MAX_INSTRUCTIONS_PER_FILE, PcHighs, REPORT_FILE, SegmentSpec,
    Translation, infer_pc_highs, prepare_db, translate, universal_newlines,
};
