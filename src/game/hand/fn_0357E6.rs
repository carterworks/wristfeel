use crate::prelude::*;

const TABLE_ENTRY_BYTES: u32 = 6;

pub fn object_palette_line1_colours_12_14_from_signal(cpu: &Cpu) -> Next {
    cpu.sync(0x0357E6)?;

    let entry_offset =
        u32::from(read_byte(object_slot::SIGNAL_FLAGS.of(cpu.a[0].long()))) * TABLE_ENTRY_BYTES;
    cpu.d[0].set_long(entry_offset);
    cpu.a[2].set_long(PALETTE_LINE1_COLOUR_12_14_TABLE + entry_offset);
    cpu.a[3].set_long(short_address(
        palette_buffer_layout::LINE1_COLOURS_12_13.of(PALETTE_BUFFER),
    ));

    write_long(cpu.a[3].long(), read_long(cpu.a[2].long()));
    cpu.a[2].advance(4);
    cpu.a[3].advance(4);
    let colour14 = read_word(cpu.a[2].long());
    write_word(cpu.a[3].long(), colour14);

    cpu.flags_move(colour14);

    // muls.w #6 takes 4 cycles beyond its base: 6 has two 0/1 transitions.
    cpu.charge(28 + 84 + 294 + 28 + 84 + 56 + 140 + 84 + 112);
    cpu.rts()
}
