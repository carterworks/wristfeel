use crate::prelude::*;

const LEFT_EDGE_X: u16 = 0x80;
const COLUMN_SHIFT: u8 = 4;
const COLUMN_BIAS: u16 = 5;
const FRAME_JITTER_MASK: u16 = 0x7;
const POSITION_COUNT_MASK: u16 = 0xF;

pub fn routine_570_jump_to_table_position(cpu: &Cpu) -> Next {
    cpu.sync(0x03F498)?;

    let object = cpu.a[0].long();
    let column = level_object::X.read(object).wrapping_sub(LEFT_EDGE_X) >> COLUMN_SHIFT;
    let jitter = FRAME_COUNTER.read() & FRAME_JITTER_MASK;
    cpu.d[0].set_word(jitter);
    let choice = (column + COLUMN_BIAS + jitter) & POSITION_COUNT_MASK;
    let entry_offset = choice * POSITION_PAIR_SIZE as u16;
    cpu.d[2].set_word(entry_offset);
    cpu.flags_move(entry_offset);
    // lsl.w #2 of a 4-bit value shifts out only zero bits, so X is clear.
    cpu.x.set(false);
    let entry = ROUTINE_570_POSITION_TABLE + u32::from(entry_offset);
    cpu.a[2].set_long(entry);
    cpu.charge(84 + 56 + 42 + 56 + 28 + 84 + 56 + 28 + 56 + 42 + 28 + 84);

    cpu.sync(0x03F4B8)?;
    write_word(OBJECT_03F0_X_FIXED.address, position_pair::X.read(entry));
    write_word(OBJECT_03F0_Y_FIXED.address, position_pair::Y.read(entry));
    level_object::X.write(object, position_pair::X.read(entry));
    let y = position_pair::Y.read(entry);
    level_object::Y.write(object, y);
    cpu.flags_move(y);
    cpu.charge(140 + 140 + 140 + 140 + 112);
    cpu.rts()
}
