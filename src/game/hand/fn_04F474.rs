use crate::prelude::*;

fn copy_long(cpu: &Cpu) -> u32 {
    let colours = read_long(cpu.a[1].long());
    write_long(cpu.a[2].long(), colours);
    cpu.a[1].advance(4);
    cpu.a[2].advance(4);
    colours
}

pub fn palette_line3_colour_12_15_load(cpu: &Cpu) -> Next {
    cpu.sync(0x04F474)?;

    // lea of an absolute short address sign-extends it, so a2 carries the high byte.
    cpu.a[2].set_long(short_address(
        palette_buffer_layout::LINE3_COLOURS_12_13.of(PALETTE_BUFFER),
    ));
    let effect_step = read_byte(EFFECT_STEP_BYTES.address);
    let entry_offset = u32::from(read_byte(
        PALETTE_LINE3_COLOUR_12_15_OFFSET_TABLE + u32::from(effect_step),
    ));
    cpu.d[0].set_long(entry_offset);
    cpu.a[1].set_long(PALETTE_LINE3_COLOUR_12_15_TABLE + entry_offset);

    copy_long(cpu);
    cpu.flags_move(copy_long(cpu));
    cpu.charge(84 + 56 + 28 + 84 + 98 + 56 + 140 + 140 + 112);
    cpu.rts()
}
