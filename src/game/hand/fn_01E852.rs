use crate::prelude::*;

const STARTED_BIT: u8 = 0x80;
const DRAW_SKIP_BIT: u8 = 0x02;
const OVERLAY_TILE_BASE: u16 = 0x403B;
const OVERLAY_SCREEN_X: u16 = 0xC0;
const OVERLAY_SCREEN_Y: u16 = 0x94;
const WIDE_MODE: u16 = 0x4C;
const WIDE_SCREEN_X: u16 = 0x120;
const WIDE_SCREEN_Y: u16 = 0x148;

pub fn screen_overlay_object_setup(cpu: &Cpu) -> Next {
    cpu.sync(0x01E852)?;

    let object = cpu.a[0].long();
    let state = read_byte(object_slot::STATE.of(object));
    write_byte(object_slot::STATE.of(object), state | STARTED_BIT);
    // bset leaves N, V and C alone and sets Z from the old bit.
    cpu.z.set(state & STARTED_BIT == 0);
    if state & STARTED_BIT != 0 {
        cpu.charge(140 + 70 + 84);
        return cpu.jump(OBJECT_DRAW_LIST_ADD, 0x01E89E);
    }

    object_slot::SCRIPT.write(object, SCREEN_OVERLAY_SPRITE_SCRIPT);
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags & !DRAW_SKIP_BIT);
    object_slot::LAYER.write(object, 0);
    object_slot::TILE_BASE.write(object, OVERLAY_TILE_BASE);
    cpu.a[1].set_long(short_address(PLAYER_OBJECT));
    cpu.flags_move(OVERLAY_TILE_BASE);
    cpu.charge(140 + 56 + 168 + 140 + 112 + 112 + 56);

    cpu.sync(0x01E878)?;
    object_slot::FRAME.write(object, 0);
    object_slot::SCREEN_X.write(object, OVERLAY_SCREEN_X);
    object_slot::SCREEN_Y.write(object, OVERLAY_SCREEN_Y);
    let mode = GAME_MODE.read();
    cpu.flags_cmp(mode, WIDE_MODE);
    if mode != WIDE_MODE {
        cpu.charge(112 + 112 + 112 + 112 + 70 + 84);
        return cpu.jump(OBJECT_DRAW_LIST_ADD, 0x01E89E);
    }
    object_slot::SCREEN_X.write(object, WIDE_SCREEN_X);
    object_slot::SCREEN_Y.write(object, WIDE_SCREEN_Y);
    cpu.flags_move(WIDE_SCREEN_Y);
    cpu.charge(112 + 112 + 112 + 112 + 56 + 112 + 112 + 84);
    cpu.jump(OBJECT_DRAW_LIST_ADD, 0x01E89E)
}
