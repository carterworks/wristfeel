use crate::prelude::*;

const LAST_ENTRY: u8 = 3;
const ENTRY_SHIFT: u32 = 3;

fn copy_long(cpu: &Cpu) {
    let colours = read_long(cpu.a[2].long());
    write_long(cpu.a[3].long(), colours);
    cpu.a[2].advance(4);
    cpu.a[3].advance(4);
    cpu.flags_move(colours);
}

pub fn palette_line3_colours_7_10_from_signal(cpu: &Cpu) -> Next {
    cpu.sync(0x024F64)?;

    let entry = read_byte(object_slot::SIGNAL_FLAGS.of(cpu.a[0].long()));
    cpu.charge(28 + 84 + 56);
    if entry > LAST_ENTRY {
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    let entry_offset = u32::from(entry.min(LAST_ENTRY)) << ENTRY_SHIFT;
    cpu.d[0].set_long(entry_offset);
    // The lsl.w shifts out only zero bits, so X and C end clear.
    cpu.x.set(false);
    cpu.a[2].set_long(PALETTE_LINE3_COLOUR_7_10_BY_SIGNAL_TABLE + entry_offset);
    let colour7 = palette_buffer_layout::LINE3_COLOUR7.of(PALETTE_BUFFER);
    cpu.a[3].set_long(short_address(colour7));

    copy_long(cpu);
    copy_long(cpu);
    cpu.charge(42 + 42 + 84 + 56 + 140 + 140 + 112);
    cpu.rts()
}
