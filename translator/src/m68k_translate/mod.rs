mod graph;
mod program;
mod replacements;
mod sync;
mod translate;

pub use graph::{CallTarget, Exit, ExitKind};
pub use program::Program;
pub use translate::{cycles, original_program, translate};
