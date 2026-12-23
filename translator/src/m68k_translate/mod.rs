mod declarations;
mod graph;
mod program;
mod replacements;
mod sync;
mod translate;

pub use declarations::PROCESSOR;
pub use graph::{CallTarget, Exit, ExitKind};
pub use program::{Program, hand_symbol, prototype, wrapper_code};
pub use replacements::sync_lists;
pub use translate::{original_program, translate};
