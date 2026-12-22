use crate::prelude::*;

const LONGS_PER_HALF: u8 = 4;
const LINE_3: u32 = 3;

fn copy_longs(cpu: &Cpu) {
    for _ in 0..LONGS_PER_HALF {
        let colours = read_long(cpu.a[0].long());
        write_long(cpu.a[1].long(), colours);
        cpu.a[0].advance(4);
        cpu.a[1].advance(4);
        cpu.flags_move(colours);
    }
    cpu.charge(4 * 140);
}

pub fn palette_line3_load_initial(cpu: &Cpu) -> Next {
    cpu.sync(0x00B67C)?;

    cpu.a[0].set_long(PALETTE_LINE3_INITIAL_TABLE);
    // lea of an absolute short address sign-extends it, so a1 carries the high byte.
    cpu.a[1].set_long(short_address(
        PALETTE_BUFFER + LINE_3 * PALETTE_LINE_LAYOUT_SIZE,
    ));
    cpu.charge(84 + 56);
    copy_longs(cpu);

    cpu.sync(0x00B68E)?;
    copy_longs(cpu);
    cpu.charge(112);
    cpu.rts()
}
