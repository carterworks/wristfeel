use crate::prelude::*;

pub fn object_palette_line3_colours_7_10_from_signal(cpu: &Cpu) -> Next {
    cpu.sync(0x031D60)?;

    let entry_offset =
        u32::from(u16::from(read_byte(object_slot::SIGNAL_FLAGS.of(cpu.a[0].long()))) * 4);
    cpu.d[0].set_long(entry_offset);
    cpu.a[2].set_long(PALETTE_LINE3_COLOUR_7_10_TABLE + entry_offset);
    cpu.a[3].set_long(short_address(
        palette_buffer_layout::LINE3_COLOUR7.of(PALETTE_BUFFER),
    ));

    write_word(cpu.a[3].long(), read_word(cpu.a[2].long()));
    cpu.a[2].advance(2);
    let colour10 = read_word(cpu.a[2].long());
    cpu.a[2].advance(2);
    write_word(
        cpu.a[3].long().wrapping_add(
            palette_buffer_layout::LINE3_COLOUR10.offset
                - palette_buffer_layout::LINE3_COLOUR7.offset,
        ),
        colour10,
    );

    cpu.flags_move(colour10);
    // X comes from lsl.w #2 of a byte, which shifts no set bit out.
    cpu.x.set(false);

    cpu.charge(28 + 84 + 42 + 28 + 84 + 56 + 84 + 112 + 112);
    cpu.rts()
}
