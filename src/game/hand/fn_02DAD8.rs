use crate::prelude::*;

const ENTRY_BYTES: u32 = 10;

pub fn object_palette_line3_colours_3_7_from_signal(cpu: &Cpu) -> Next {
    cpu.sync(0x02DAD8)?;

    let choice = u32::from(read_byte(
        PALETTE_LINE3_COLOUR_3_7_CHOICE_TABLE
            + u32::from(read_byte(object_slot::SIGNAL_FLAGS.of(cpu.a[0].long()))),
    ));
    let entry_offset = choice * ENTRY_BYTES;
    cpu.d[0].set_long(entry_offset);
    cpu.flags_move(entry_offset);
    // muls.w #10 takes 4 cycles beyond its base: 10 with a 0 appended has four 0/1 transitions.
    cpu.charge(28 + 84 + 98 + 294 + 56);

    cpu.sync(0x02DAE6)?;

    let mut entry = PALETTE_LINE3_COLOUR_3_7_TABLE + entry_offset;
    let mut colours = short_address(palette_buffer_layout::LINE3_COLOURS_3_4.of(PALETTE_BUFFER));
    let colours_3_4 = read_long(entry);
    write_long(colours, colours_3_4);
    entry = entry.wrapping_add(4);
    colours = colours.wrapping_add(4);
    let colours_5_6 = read_long(entry);
    write_long(colours, colours_5_6);
    entry = entry.wrapping_add(4);
    colours = colours.wrapping_add(4);
    let colour7 = read_word(entry);
    write_word(colours, colour7);
    cpu.a[2].set_long(entry.wrapping_add(2));
    cpu.a[3].set_long(colours.wrapping_add(2));
    cpu.flags_move(colour7);

    cpu.charge(84 + 56 + 140 + 140 + 84 + 112);
    cpu.rts()
}
