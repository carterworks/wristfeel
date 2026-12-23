use crate::prelude::*;

const PALETTE_REQUEST_BIT: u8 = 0x01;
const CYCLE_MASK: u16 = 0x7F;
const FOLLOW_PHASE: u16 = 2;
const ALTERNATE_LINE_BIT: u8 = 0x10;
const PALETTE_LINE_BYTES: u32 = 0x20;
const LINE_LONGS: u32 = 8;

pub fn palette_request_apply(cpu: &Cpu) -> Next {
    cpu.sync(0x051D92)?;

    let requests = SCENE_FLAGS.read();
    SCENE_FLAGS.write(requests & !PALETTE_REQUEST_BIT);
    cpu.z.set(requests & PALETTE_REQUEST_BIT == 0);
    if requests & PALETTE_REQUEST_BIT == 0 {
        cpu.charge(140 + 70 + 112);
        return cpu.rts();
    }
    let phase = FRAME_COUNTER.read() & CYCLE_MASK;
    cpu.d[0].set_word(phase);
    cpu.charge(140 + 84 + 84 + 56);
    if phase != 0 {
        cpu.flags_cmp(phase, FOLLOW_PHASE);
        if phase != FOLLOW_PHASE {
            cpu.charge(56 + 56 + 56 + 112);
            return cpu.rts();
        }
        cpu.a[1].set_long(PALETTE_REQUEST_FOLLOW_TABLE);
        cpu.charge(56 + 56 + 70 + 84 + 70);
    } else {
        cpu.a[1].set_long(PALETTE_REQUEST_START_TABLES);
        cpu.charge(70 + 84 + 112);
        let options = GAME_OPTION_FLAGS.read();
        cpu.z.set(options & ALTERNATE_LINE_BIT == 0);
        if options & ALTERNATE_LINE_BIT != 0 {
            cpu.a[1].advance(PALETTE_LINE_BYTES);
            cpu.charge(84 + 56);
        } else {
            cpu.charge(70);
        }
    }
    cpu.a[2].set_long(short_address(PALETTE_BUFFER));
    cpu.d[7].set_long(LINE_LONGS - 1);
    cpu.flags_move(LINE_LONGS - 1);
    cpu.charge(56 + 28);

    loop {
        cpu.sync(0x051DD2)?;

        let colours = read_long(cpu.a[1].long());
        write_long(cpu.a[2].long(), colours);
        cpu.a[1].advance(4);
        cpu.a[2].advance(4);
        cpu.flags_move(colours);
        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        if remaining == 0xFFFF {
            cpu.charge(140 + 98 + 112);
            return cpu.rts();
        }
        cpu.charge(140 + 70);
    }
}
