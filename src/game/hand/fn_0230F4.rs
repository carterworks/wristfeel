use crate::prelude::*;

const HIDDEN_FLAG: u8 = 0x02;
const TILE_STEP: u16 = 0x6000;
const START_LAYER: u8 = 2;
const RUNNING_STATE: u8 = 4;
const RESUME_STATE: u8 = 0x18;
const START_ANIMATION: u16 = 4;
const SCORE_RECORD: u16 = 0x0D;

pub fn routine_410_start(cpu: &Cpu) -> Next {
    cpu.sync(0x0230F4)?;

    let object = cpu.a[0].long();
    level_object::SUBSTATE.write(object, object_slot::FRAME.read(object));
    object_slot::SCRIPT.write(object, ROUTINE_410_SPRITE_SCRIPT);
    object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) | HIDDEN_FLAG);
    let tile_base = object_slot::TILE_BASE.read(object);
    let moved_tile_base = tile_base.wrapping_add(TILE_STEP);
    object_slot::TILE_BASE.write(object, moved_tile_base);
    state_timer_object::STATE_FRAMES.write(object, 0);
    // X comes from the addi; the bset and the moves leave X alone.
    cpu.flags_add(tile_base, TILE_STEP);
    cpu.flags_move(0u16);
    cpu.charge(70 + 140 + 168 + 140 + 140 + 112);

    cpu.sync(0x023302)?;

    object_slot::LAYER.write(object, START_LAYER);
    write_byte(object_slot::STATE.of(object), RUNNING_STATE);
    state_timer_object::RESUME_STATE.write(object, RESUME_STATE);
    object_slot::ANIMATION.write(object, START_ANIMATION);
    state_timer_object::SCORE_INDEX.write(object, SCORE_RECORD);
    object_slot::VELOCITY_X.write(object, 0);
    object_slot::VELOCITY_Y.write(object, 0);
    cpu.flags_move(0u32);
    cpu.charge(112 + 112 + 112 + 112 + 112 + 168 + 112);
    cpu.rts()
}
