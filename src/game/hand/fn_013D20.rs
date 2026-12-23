use crate::prelude::*;

const PALETTE_LINE_BYTES: u32 = 0x20;

pub fn palette_line1_rotate_colours_9_15(cpu: &Cpu) -> Next {
    cpu.sync(0x013D20)?;

    let line = PALETTE_BUFFER + PALETTE_LINE_BYTES;
    let wrapped = palette_line_layout::COLOUR15.read(line);
    write_long(
        palette_line_layout::COLOUR14.of(line),
        read_long(palette_line_layout::COLOUR13.of(line)),
    );
    write_long(
        palette_line_layout::COLOUR12.of(line),
        read_long(palette_line_layout::COLOUR11.of(line)),
    );
    write_long(
        palette_line_layout::COLOUR10.of(line),
        read_long(palette_line_layout::COLOUR9.of(line)),
    );
    palette_line_layout::COLOUR9.write(line, wrapped);

    // lea with an absolute short address sign-extends it into the full 32-bit register.
    cpu.a[0].set_long(short_address(line));
    cpu.d[6].set_word(wrapped);
    cpu.flags_move(wrapped);

    cpu.charge(56 + 84 + 196 + 196 + 196 + 84 + 112);
    cpu.rts()
}
