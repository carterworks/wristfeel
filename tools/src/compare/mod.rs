//! Runs a rewrite and the original from the same starting states, and finds whether anything differs.
//! `ristar-dev verify` links this with the two, compiled from C.

pub mod case;
mod coverage;
pub mod cpu;
mod difference;
mod directed;
mod hooks;
mod machine;
mod prepare;
mod ram;
mod random;
mod report;
mod runner;
mod session;
mod state;
#[path = "../../../src/platform/timing.rs"]
mod timing;
#[path = "../../../src/platform/timing_exports.rs"]
mod timing_exports;
mod trace;
mod watchdog;
