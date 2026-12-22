use crate::prelude::*;

const HANDLER_PAIR_BYTES: u32 = 8;
const HINT_HANDLER_OFFSET: u8 = 0;
const FRAME_CALLBACK_OFFSET: u8 = 4;

fn pair_longword(pair: u32, offset: u8) -> u32 {
    read_long(pair + u32::from(offset))
}

pub fn hint_table_install(cpu: &Cpu) -> Next {
    cpu.sync(0x008F32)?;

    let scene = u32::from(SCENE_ID.read());
    let row = u32::from(read_byte(SCENE_HINT_ROW_TABLE + scene));
    let pair_offset = row * HANDLER_PAIR_BYTES;
    let pair = HINT_HANDLER_PAIR_TABLE + pair_offset;

    let hint_handler = pair_longword(pair, HINT_HANDLER_OFFSET);
    let frame_callback = pair_longword(pair, FRAME_CALLBACK_OFFSET);
    hint_trampoline_layout::TARGET.write(HINT_TRAMPOLINE, hint_handler);
    VINT_FRAME_CALLBACK.write(frame_callback);

    cpu.d[0].set_long(pair_offset);
    cpu.a[2].set_long(pair);
    cpu.flags_move(frame_callback);
    // the lsl.l #3 left X at bit 29 of the row byte, which is always 0
    cpu.x.set(false);

    cpu.charge(28 + 84 + 98 + 56 + 42 + 84 + 196 + 196 + 112);
    cpu.rts()
}
