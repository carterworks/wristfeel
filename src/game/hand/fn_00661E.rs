use crate::prelude::*;

const PHASE_MASK: u16 = 0xFF;
const COSINE_OFFSET: u16 = 0x80;

pub fn sine_cosine_pair(cpu: &Cpu) -> Next {
    cpu.sync(0x00661E)?;

    let phase = cpu.d[0].word() & PHASE_MASK;
    let sine_index = phase * 2;
    let cosine_index = sine_index + COSINE_OFFSET;

    let sine = read_word(SINE_TABLE + u32::from(sine_index));
    let cosine = read_word(SINE_TABLE + u32::from(cosine_index));

    cpu.d[0].set_word(cosine_index);
    cpu.d[1].set_word(cosine);
    cpu.d[2].set_word(sine);
    // X is cleared by the original's add.w, which the move that ends it does not touch.
    cpu.x.set(false);
    cpu.flags_move(cosine);
    cpu.charge(56 + 28 + 98 + 56 + 98 + 112);
    cpu.rts()
}
