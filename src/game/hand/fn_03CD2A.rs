use crate::prelude::*;

const COLOUR_ROW_SHIFT: u8 = 4;
const COLOURS_PER_ROW_MASK: u16 = 7;

pub fn advance_object_step(cpu: &Cpu) -> Next {
    cpu.sync(0x03CD2A)?;

    let health = routine_5d8_object::HEALTH.read(cpu.a[0].long());
    let delay = read_byte(COLOUR_CYCLE_DELAY_BY_HEALTH_TABLE + u32::from(health));
    cpu.d[1].set_long(u32::from(delay));
    let row_offset = u16::from(health) << COLOUR_ROW_SHIFT;
    cpu.a[2].set_long(COLOUR_CYCLE_ROWS_BY_HEALTH_TABLE + u32::from(row_offset));

    let previous_count = COLOUR_CYCLE_DELAY_COUNT.read();
    let count = previous_count.wrapping_add(1);
    COLOUR_CYCLE_DELAY_COUNT.write(count);
    cpu.d[0].set_long(u32::from(count));
    // X comes from the addq; the move and the cmp after it leave X alone.
    cpu.flags_add(previous_count, 1);
    cpu.flags_cmp(count, delay);
    cpu.charge(28 + 28 + 84 + 98 + 42 + 56 + 84 + 28 + 112 + 84 + 28);
    if (count as i8) <= delay as i8 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(56);

    cpu.sync(0x03CD4A)?;

    COLOUR_CYCLE_DELAY_COUNT.write(0);
    let index = COLOUR_CYCLE_INDEX.read();
    COLOUR_CYCLE_INDEX.write(index.wrapping_add(1) & COLOURS_PER_ROW_MASK);
    let word_offset = u32::from(index.wrapping_add(index));
    cpu.d[0].set_long(word_offset);
    cpu.a[2].advance(short_address(word_offset));
    // lea with an absolute short address sign-extends it into the full 32-bit register.
    cpu.a[3].set_long(short_address(
        palette_buffer_layout::LINE3_COLOUR11.of(PALETTE_BUFFER),
    ));
    let colour = read_word(cpu.a[2].long());
    write_word(cpu.a[3].long(), colour);
    // X comes from the add.w d0,d0; the move after it leaves X alone.
    cpu.flags_add(index, index);
    cpu.flags_move(colour);
    cpu.charge(112 + 84 + 112 + 140 + 28 + 56 + 56 + 84 + 112);
    cpu.rts()
}
