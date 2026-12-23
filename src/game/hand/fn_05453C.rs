use crate::prelude::*;

const SEGMENT_OFFSET_MASK: u16 = 0x3F;
const ODD_SEGMENT_BIT: u16 = 0x40;
const SEGMENT_SIZE: u8 = 0x40;
const SEGMENT_SHIFT: u8 = 6;
const SEGMENT_INDEX_MASK: u16 = 7;

pub fn angle_split_segment(cpu: &Cpu) -> Next {
    cpu.sync(0x05453C)?;

    let angle = cpu.d[0].word();
    let mut offset = angle & SEGMENT_OFFSET_MASK;
    cpu.charge(28 + 56 + 70);

    if angle & ODD_SEGMENT_BIT != 0 {
        let negated = offset.wrapping_neg();
        let low = negated as u8;
        let mirrored_low = low.wrapping_add(SEGMENT_SIZE);
        offset = negated & 0xFF00 | u16::from(mirrored_low);
        // X keeps the carry of the byte add: the moves and masks after it leave X alone.
        cpu.x.set(mirrored_low < low);
        cpu.charge(56 + 28 + 56);
    } else {
        cpu.charge(70);
    }

    let segment = angle >> SEGMENT_SHIFT & SEGMENT_INDEX_MASK;
    let code = read_byte(ANGLE_SEGMENT_CODE_TABLE + u32::from(segment));

    cpu.d[1].set_word(offset);
    cpu.d[2].set_word(u16::from(code));
    cpu.a[3].set_long(ANGLE_SEGMENT_CODE_TABLE);
    cpu.flags_move(code);

    cpu.charge(28 + 42 + 84 + 56 + 56 + 98 + 112);
    cpu.rts()
}
