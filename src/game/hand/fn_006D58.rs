use crate::prelude::*;

const SOURCE_MID_LOW_REGISTERS: u32 = 0x9600_9500;
const SOURCE_HIGH_REGISTER: u16 = 0x9700;
const BYTE_MASK: u32 = 0xFF;

pub fn dma_source_registers(cpu: &Cpu) -> Next {
    cpu.sync(0x006D58)?;

    let source = cpu.d[0].long();
    let mut cursor = cpu.a[1].long();
    write_long(cursor, source);
    cursor = cursor.wrapping_add(4);

    let source_words = source >> 1;
    let mid_byte = source_words >> 8 & BYTE_MASK;
    let low_byte = source_words & BYTE_MASK;
    let mid_low = SOURCE_MID_LOW_REGISTERS | mid_byte << 16 | low_byte;
    write_long(cursor, mid_low);
    cursor = cursor.wrapping_add(4);

    let high = SOURCE_HIGH_REGISTER | (source_words >> 16) as u16 & BYTE_MASK as u16;
    write_word(cursor, high);
    cursor = cursor.wrapping_add(2);

    cpu.d[0].set_long(mid_low);
    cpu.d[1].set_long(source_words << 16 | u32::from(high));
    cpu.a[1].set_long(cursor);
    cpu.flags_move(high);
    // X comes from the lsr.w #8, whose last bit out is always a zero from the lsl.l #8 before it.
    cpu.x.set(false);
    cpu.charge(84 + 56 + 14 + 28 + 112 + 56 + 112 + 42 + 112 + 112 + 84 + 28 + 56 + 56 + 56 + 112);
    cpu.rts()
}
