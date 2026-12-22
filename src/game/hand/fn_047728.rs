use crate::prelude::*;

const QUARTER_TURN: u16 = 0x40;
const ANGLE_OFFSET_MASK: u16 = 0x1FE;
const QUARTER_PERIOD_BYTES: u32 = 0x80;
const SCALE_SHIFT: u8 = 6;

pub fn wave_object_set_x_offset(cpu: &Cpu) -> Next {
    cpu.sync(0x047728)?;

    let angle_offset =
        cpu.d[0].word().wrapping_add(QUARTER_TURN).wrapping_mul(2) & ANGLE_OFFSET_MASK;
    cpu.d[0].set_word(angle_offset);
    cpu.a[1].set_long(SINE_TABLE + QUARTER_PERIOD_BYTES);
    let sample = read_word(cpu.a[1].long().wrapping_add(u32::from(angle_offset)));
    let offset = (sample as i16 >> SCALE_SHIFT) as u16;
    cpu.d[3].set_long(u32::from(offset));
    wave_object::X_WAVE_OFFSET.write(cpu.a[0].long(), offset);
    // X keeps the last bit the asr.w #6 shifted out.
    cpu.x.set(sample >> (SCALE_SHIFT - 1) & 1 != 0);
    cpu.flags_move(offset);

    cpu.charge(56 + 28 + 56 + 28 + 84 + 98 + 42 + 84 + 84 + 112);
    cpu.rts()
}
