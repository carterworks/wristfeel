use crate::prelude::*;

const PALETTE_LINE_LONGS: u8 = 8;
const LONGS_PER_LUMP: u8 = 4;

pub fn palette_line_copy(cpu: &Cpu) -> Next {
    cpu.sync(0x01100A)?;

    // Eight long moves plus the return exceed the 1120-clock lump cap, so the copy is split in
    // half.
    for _ in 0..LONGS_PER_LUMP {
        let color_pair = read_long(cpu.a[0].long());
        cpu.a[0].advance(4);
        write_long(cpu.a[1].long(), color_pair);
        cpu.a[1].advance(4);
        cpu.flags_move(color_pair);
        cpu.charge(140);
    }

    cpu.sync(0x011012)?;

    for _ in LONGS_PER_LUMP..PALETTE_LINE_LONGS {
        let color_pair = read_long(cpu.a[0].long());
        cpu.a[0].advance(4);
        write_long(cpu.a[1].long(), color_pair);
        cpu.a[1].advance(4);
        cpu.flags_move(color_pair);
        cpu.charge(140);
    }

    cpu.charge(112);
    cpu.rts()
}
