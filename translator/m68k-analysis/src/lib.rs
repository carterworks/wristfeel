//! Static analysis of a 68000 image for the static translation: a byte-exact
//! port of the Python `tools/m68k/analysis.py`, `jumptables.py`,
//! `indirect_db.py`, `objscript.py` and the library half of `deferral.py`.
//!
//! The library is pure: database files are passed in as text, so it builds
//! for `wasm32-unknown-unknown`. Results match the Python's byte for byte,
//! including dict insertion order, and errors carry the Python's exception
//! kind and message.

#![warn(missing_docs)]

pub mod analysis;
pub mod deferral;
pub mod error;
pub mod indirect_db;
pub mod json;
pub mod jumptables;
pub mod objscript;
pub mod ordered;
pub mod python;
#[cfg(test)]
mod test_support;
mod unicode_tables;

pub use analysis::{
    Analysis, DB_FILES, Db, Function, analyze, join_path, read_edges, read_entries, read_names,
    scanner_kind,
};
pub use error::{Error, ErrorKind};
pub use indirect_db::SiteDb;
pub use json::Json;
pub use jumptables::{Idiom, Table, TableKind};
pub use ordered::IndexMap;
