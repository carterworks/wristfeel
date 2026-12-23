use crate::prelude::*;

const CYCLE_STEPS_MASK: u16 = 0x0007;
const TABLE_ENTRY_BYTES: u16 = 4;

pub fn palette_cycle_line0_colours_11_12(cpu: &Cpu) -> Next {
    cpu.sync(0x013D04)?;

    cpu.a[0].set_long(short_address(PALETTE_BUFFER));
    let step = TILE_ANIM_STEP_X.read().wrapping_add(1) & CYCLE_STEPS_MASK;
    TILE_ANIM_STEP_X.write(step);

    let entry_offset = step * TABLE_ENTRY_BYTES;
    let colours = read_long(PALETTE_CYCLE_COLOUR_PAIR_TABLE + u32::from(entry_offset));
    palette_buffer_layout::LINE0_COLOURS_11_12.write(cpu.a[0].long(), colours);

    cpu.d[0].set_word(entry_offset);
    // X comes from the asl.w, whose last bit out is always 0 for a step below 8.
    cpu.x.set(false);
    cpu.flags_move(colours);

    cpu.charge(56 + 84 + 28 + 56 + 84 + 70 + 210 + 112);
    cpu.rts()
}
