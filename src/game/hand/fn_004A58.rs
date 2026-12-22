use crate::prelude::*;

const SHIFT_COUNT_MASK: u32 = 0x3F;
const WORD_BITS: u32 = 16;
const MASK_ENTRY_SIZE: u32 = 2;
const CLOCKS_BEFORE_SHIFT: i64 = 28 + 28 + 28;

pub fn bitstream_peek(cpu: &Cpu) -> Next {
    cpu.sync(0x004A58)?;

    let count = cpu.d[0].word();
    let window_bits = cpu.d[6].word();
    let window = u32::from(cpu.d[5].word());
    let excess_bits = window_bits.wrapping_sub(count);
    let distance = u32::from(excess_bits) & SHIFT_COUNT_MASK;
    let aligned = window.checked_shr(distance).unwrap_or(0) as u16;

    cpu.d[7].set_word(excess_bits);
    cpu.d[1].set_word(aligned);
    cpu.flags_move(aligned);
    if distance == 0 {
        // A zero-bit shift leaves X as the subtraction's borrow.
        cpu.x.set(window_bits < count);
    } else {
        let is_last_bit_out = distance <= WORD_BITS && window >> (distance - 1) & 1 != 0;
        cpu.c.set(is_last_bit_out);
        cpu.x.set(is_last_bit_out);
        cpu.refresh_skip(CLOCKS_BEFORE_SHIFT + 14 * i64::from(distance));
    }
    let shifting = i64::from(distance);
    cpu.charge(CLOCKS_BEFORE_SHIFT + 42 + 14 * shifting);

    cpu.sync(0x004A60)?;

    let doubled = count.wrapping_mul(2);
    let mask_entry = BITSTREAM_MASK_TABLE
        .wrapping_add(sign_extended(doubled))
        .wrapping_sub(MASK_ENTRY_SIZE);
    let field = aligned & read_word(mask_entry);

    cpu.d[0].set_word(doubled);
    cpu.d[1].set_word(field);
    cpu.flags_move(field);
    cpu.x.set(count >> 15 != 0);

    cpu.charge(28 + 98 + 112);
    cpu.rts()
}
