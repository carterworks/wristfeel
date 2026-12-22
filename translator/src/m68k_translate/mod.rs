mod metadata;
mod program;
mod replacements;
mod sync;
mod translate;

pub use metadata::{CallTarget, Exit, ExitKind};
pub use program::Program;
pub use translate::{cycles, original_program, translate};
