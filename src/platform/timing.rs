//! How long the 68000 multiplies and divides, which depends on the numbers. The verifier uses this file too.

#[unsafe(export_name = "m68k_mulu_extra_cycles")]
pub extern "C" fn mulu_extra_cycles(factor: u16) -> i64 {
    2 * i64::from(factor.count_ones())
}

#[unsafe(export_name = "m68k_muls_extra_cycles")]
pub extern "C" fn muls_extra_cycles(factor: u16) -> i64 {
    2 * i64::from((factor << 1 ^ factor).count_ones())
}

#[unsafe(export_name = "m68k_divu_cycles")]
pub extern "C" fn divu_cycles(dividend: u32, divisor: u16) -> i64 {
    if divisor == 0 {
        return 38;
    }
    if dividend >> 16 >= u32::from(divisor) {
        return 10;
    }
    let high = u32::from(divisor) << 16;
    let mut remainder = dividend;
    let mut cycles = 76;
    for _ in 0..15 {
        let is_shifted_out = remainder >> 31 != 0;
        remainder <<= 1;
        if is_shifted_out {
            remainder = remainder.wrapping_sub(high);
        } else if remainder >= high {
            remainder -= high;
            cycles += 2;
        } else {
            cycles += 4;
        }
    }
    cycles
}

#[unsafe(export_name = "m68k_divs_cycles")]
pub extern "C" fn divs_cycles(dividend: u32, divisor: u16) -> i64 {
    if divisor == 0 {
        return 38;
    }
    let (dividend, divisor) = (dividend as i32, i32::from(divisor as i16));
    let sign_cycles = if dividend < 0 { 14 } else { 12 };
    // The magnitude wraps as the reference's does, so the lowest number stays negative.
    let magnitude = dividend.wrapping_abs();
    if magnitude >> 16 >= divisor.abs() {
        return sign_cycles + 4;
    }
    let quotient = magnitude.wrapping_div(divisor.abs());
    let zeros = (quotient >> 1 & 0x7FFF).count_zeros() - 17;
    let divisor_cycles = match (divisor < 0, dividend < 0) {
        (true, _) => 0,
        (false, true) => 2,
        (false, false) => -2,
    };
    sign_cycles + 110 + divisor_cycles + 2 * i64::from(zeros)
}
