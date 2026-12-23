//! timing.rs for translated C. Apart from it, because the verifier lets a rewritten function call nothing outside.

use super::timing;

#[unsafe(no_mangle)]
pub extern "C" fn m68k_mulu_extra_cycles(factor: u16) -> i64 {
    timing::mulu_extra_cycles(factor)
}

#[unsafe(no_mangle)]
pub extern "C" fn m68k_muls_extra_cycles(factor: u16) -> i64 {
    timing::muls_extra_cycles(factor)
}

#[unsafe(no_mangle)]
pub extern "C" fn m68k_divu_cycles(dividend: u32, divisor: u16) -> i64 {
    timing::divu_cycles(dividend, divisor)
}

#[unsafe(no_mangle)]
pub extern "C" fn m68k_divs_cycles(dividend: u32, divisor: u16) -> i64 {
    timing::divs_cycles(dividend, divisor)
}
