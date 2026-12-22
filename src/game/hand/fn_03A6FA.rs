use crate::prelude::*;

const ENTRY_OFFSET_MASK: u8 = 0x78;

pub fn object_palette_line3_colours_3_6_from_signal(cpu: &Cpu) -> Next {
    cpu.sync(0x03A6FA)?;

    let entry_offset =
        u32::from(read_byte(object_slot::SIGNAL_FLAGS.of(cpu.a[0].long())) & ENTRY_OFFSET_MASK);
    cpu.d[0].set_long(entry_offset);
    cpu.a[2].set_long(PALETTE_LINE3_COLOUR_3_6_TABLE + entry_offset);
    cpu.a[3].set_long(short_address(
        palette_buffer_layout::LINE3_COLOURS_3_4.of(PALETTE_BUFFER),
    ));

    write_long(cpu.a[3].long(), read_long(cpu.a[2].long()));
    cpu.a[2].advance(4);
    cpu.a[3].advance(4);
    let colours_5_6 = read_long(cpu.a[2].long());
    write_long(cpu.a[3].long(), colours_5_6);

    cpu.flags_move(colours_5_6);

    cpu.charge(28 + 84 + 56 + 84 + 56 + 140 + 140 + 112);
    cpu.rts()
}
