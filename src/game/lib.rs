//! The functions of the game that are written by hand, for the C that the translator writes around them.

pub mod prelude;

pub mod names {
    include!("../../build/gen/names.rs");
}

include!("../../build/gen/functions.rs");
