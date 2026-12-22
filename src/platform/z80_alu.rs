//! The Z80's arithmetic and rotations: what each makes of its operands and of the flags.
//! The translated sound driver calls these functions with its own registers.

use crate::z80::Z80;

const CARRY: u8 = 0x01;
const SUBTRACT: u8 = 0x02;
/// Even parity after a rotation, overflow after an arithmetic one.
const PARITY: u8 = 0x04;
const HALF_CARRY: u8 = 0x10;
const ZERO: u8 = 0x40;
const SIGN: u8 = 0x80;
/// Two bits without a meaning, which most operations copy from their result.
const COPIED: u8 = 0x28;

const fn when(condition: bool, flag: u8) -> u8 {
    if condition { flag } else { 0 }
}

const fn sign_and_zero(result: u8) -> u8 {
    result & (SIGN | COPIED) | when(result == 0, ZERO)
}

#[unsafe(no_mangle)]
extern "C" fn z80_add8(z: &mut Z80, a: u8, b: u8, carry: u8) -> u8 {
    let sum = u16::from(a) + u16::from(b) + u16::from(carry);
    let result = sum as u8;
    z.f = sign_and_zero(result)
        | when((a & 0x0F) + (b & 0x0F) + carry > 0x0F, HALF_CARRY)
        | when(!(a ^ b) & (a ^ result) & 0x80 != 0, PARITY)
        | when(sum > 0xFF, CARRY);
    result
}

#[unsafe(no_mangle)]
extern "C" fn z80_sub8(z: &mut Z80, a: u8, b: u8, borrow: u8) -> u8 {
    let result = a.wrapping_sub(b).wrapping_sub(borrow);
    z.f = sign_and_zero(result)
        | SUBTRACT
        | when(a & 0x0F < (b & 0x0F) + borrow, HALF_CARRY)
        | when((a ^ b) & (a ^ result) & 0x80 != 0, PARITY)
        | when(u16::from(a) < u16::from(b) + u16::from(borrow), CARRY);
    result
}

/// A subtraction that keeps only the flags, and copies the two bits from its operand.
#[unsafe(no_mangle)]
extern "C" fn z80_cp8(z: &mut Z80, a: u8, b: u8) {
    z80_sub8(z, a, b, 0);
    z.f = z.f & !COPIED | b & COPIED;
}

#[unsafe(no_mangle)]
extern "C" fn z80_inc8(z: &mut Z80, value: u8) -> u8 {
    let carry = z.f & CARRY;
    let result = z80_add8(z, value, 1, 0);
    z.f = z.f & !CARRY | carry;
    result
}

#[unsafe(no_mangle)]
extern "C" fn z80_dec8(z: &mut Z80, value: u8) -> u8 {
    let carry = z.f & CARRY;
    let result = z80_sub8(z, value, 1, 0);
    z.f = z.f & !CARRY | carry;
    result
}

const fn rotate_a(z: &mut Z80, result: u8, carry: bool) {
    z.a = result;
    z.f = z.f & (SIGN | ZERO | PARITY) | result & COPIED | when(carry, CARRY);
}

#[unsafe(no_mangle)]
extern "C" fn z80_rrca(z: &mut Z80) {
    rotate_a(z, z.a.rotate_right(1), z.a & 1 != 0);
}

#[unsafe(no_mangle)]
extern "C" fn z80_rla(z: &mut Z80) {
    rotate_a(z, z.a << 1 | z.f & CARRY, z.a & 0x80 != 0);
}

#[unsafe(no_mangle)]
extern "C" fn z80_rra(z: &mut Z80) {
    rotate_a(z, z.a >> 1 | (z.f & CARRY) << 7, z.a & 1 != 0);
}

#[unsafe(no_mangle)]
extern "C" fn z80_rl(z: &mut Z80, value: u8) -> u8 {
    let result = value << 1 | z.f & CARRY;
    z.f = sign_and_zero(result)
        | when(result.count_ones().is_multiple_of(2), PARITY)
        | when(value & 0x80 != 0, CARRY);
    result
}

/// `copied_from` depends on where the value came from.
#[unsafe(no_mangle)]
extern "C" fn z80_bit(z: &mut Z80, value: u8, bit: u8, copied_from: u8) {
    let tested = value & (1 << bit);
    z.f = z.f & CARRY
        | HALF_CARRY
        | copied_from & COPIED
        | when(tested == 0, ZERO | PARITY)
        | tested & SIGN;
}

#[unsafe(no_mangle)]
extern "C" fn z80_add16(z: &mut Z80, a: u16, b: u16) -> u16 {
    let (result, carry) = a.overflowing_add(b);
    z.f = z.f & (SIGN | ZERO | PARITY)
        | (result >> 8) as u8 & COPIED
        | when((a & 0x0FFF) + (b & 0x0FFF) > 0x0FFF, HALF_CARRY)
        | when(carry, CARRY);
    result
}

/// For a copy of `value` with `left` more to go.
#[unsafe(no_mangle)]
extern "C" fn z80_ldi_flags(z: &mut Z80, value: u8, left: u16) {
    let sum = z.a.wrapping_add(value);
    z.f = z.f & (SIGN | ZERO | CARRY)
        | sum & 0x08
        | when(sum & 0x02 != 0, 0x20)
        | when(left != 0, PARITY);
}
