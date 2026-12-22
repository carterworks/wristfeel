mod graph;
mod program;
mod replacements;
mod sync;
mod translate;

pub use graph::{CallTarget, Exit, ExitKind};
pub use program::{Program, RUST_PREFIX, prototype, wrapper_code};
pub use translate::{original_program, translate};
