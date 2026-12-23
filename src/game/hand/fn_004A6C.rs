use crate::prelude::*;

const BITS_PER_REFILL: u16 = 8;
const REFILL_THRESHOLD: u16 = 9;

pub fn bitstream_skip(cpu: &Cpu) -> Next {
    cpu.sync(0x004A6C)?;

    let bits_to_skip = cpu.d[0].word();
    let bits_available = cpu.d[6].word();
    let bits_remaining = bits_available.wrapping_sub(bits_to_skip);

    if bits_remaining >= REFILL_THRESHOLD {
        cpu.d[6].set_word(bits_remaining);
        cpu.flags_cmp(bits_remaining, REFILL_THRESHOLD);
        // cmp.w leaves X alone, so X is still the borrow of the subtraction.
        cpu.x.set(bits_available < bits_to_skip);
        cpu.charge(28 + 56 + 70 + 112);
        return cpu.rts();
    }

    let bit_buffer = cpu.d[5].word();
    let next_byte = read_byte(cpu.a[0].long());
    cpu.a[0].advance(1);
    cpu.d[5].set_word(bit_buffer << 8 | u16::from(next_byte));
    cpu.d[6].set_word(bits_remaining.wrapping_add(BITS_PER_REFILL));
    cpu.flags_move(next_byte);
    // The shift sets X to the bit it pushes out, and move.b leaves X alone.
    cpu.x.set(bit_buffer >> 8 & 1 != 0);
    cpu.charge(28 + 56 + 56 + 28 + 42 + 112 + 56 + 112);
    cpu.rts()
}
