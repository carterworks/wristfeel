use crate::prelude::*;

const NEXT_STATE_STEP: u8 = 4;
const TILE_BASE: u16 = 0x534;
const LAYER: u8 = 1;
const BLINK_FRAMES: u16 = 0x3C;
const FIRST_FRAME: u8 = 0;

pub fn release_wait_object_appear_at_leader(cpu: &Cpu) -> Next {
    cpu.sync(0x050104)?;

    let object = cpu.a[0].long();
    let state = level_object::STATE.read(object);
    let next_state = state.wrapping_add(NEXT_STATE_STEP);
    level_object::STATE.write(object, next_state);
    cpu.flags_add(state, NEXT_STATE_STEP);
    object_slot::SCRIPT.write(object, ROUTINE_3DC_SPRITE_SCRIPT);
    object_slot::TILE_BASE.write(object, TILE_BASE);
    object_slot::LAYER.write(object, LAYER);
    release_wait_object::BLINK_COUNTDOWN.write(object, BLINK_FRAMES);
    cpu.flags_move(BLINK_FRAMES);
    cpu.charge(70 + 112 + 168 + 112 + 112 + 112);

    cpu.sync(0x0501CE)?;
    object_slot::FRAME.write(object, FIRST_FRAME);
    cpu.a[2].set_long(sign_extended(follower_object::LEADER.read(object)));
    level_object::X.write(object, level_object::X.read(cpu.a[2].long()));
    let y = level_object::Y.read(cpu.a[2].long());
    level_object::Y.write(object, y);
    cpu.flags_move(y);
    cpu.charge(112 + 84 + 140 + 140 + 112);
    cpu.rts()
}
