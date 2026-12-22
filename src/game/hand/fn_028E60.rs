use crate::prelude::*;

const TILE_BASE_STEP: u16 = 0x6000;
const START_LAYER: u8 = 2;
const START_X: u16 = 0x10;
const WALK_STATE: u8 = 4;
const START_SCORE_INDEX: u16 = 0x1E;
const START_RESUME_STATE: u8 = 0x18;
const START_WALK_SPEED: u16 = 0x40;

pub fn routine_470_start(cpu: &Cpu) -> Next {
    cpu.sync(0x028E60)?;

    let object = cpu.a[0].long();
    object_slot::SCRIPT.write(object, ROUTINE_470_SPRITE_SCRIPT);
    let tile_base = object_slot::TILE_BASE.read(object);
    object_slot::TILE_BASE.write(object, tile_base.wrapping_add(TILE_BASE_STEP));
    // X keeps the carry of the addi.w: the moves after it leave X alone.
    cpu.x
        .set(u32::from(tile_base) + u32::from(TILE_BASE_STEP) > 0xFFFF);
    object_slot::LAYER.write(object, START_LAYER);
    cpu.charge(70 + 168 + 140 + 112 + 84);
    if object_slot::FRAME.read(object) == 0 {
        cpu.charge(70);
    } else {
        level_object::X.write(object, START_X);
        cpu.charge(56 + 112);
    }
    object_slot::FRAME.write(object, 0);
    level_object::STATE.write(object, WALK_STATE);
    level_object::X_FRACTION.write(object, 0);
    cpu.flags_move(0u16);
    cpu.charge(112 + 112 + 112);

    cpu.sync(0x028F26)?;

    let object = cpu.a[0].long();
    level_object::Y_FRACTION.write(object, 0);
    write_long(object_slot::VELOCITY_X.of(object), 0);
    state_timer_object::SCORE_INDEX.write(object, START_SCORE_INDEX);
    state_timer_object::RESUME_STATE.write(object, START_RESUME_STATE);
    level_object::SUBSTATE.write(object, 0);
    routine_470_object::WALK_SPEED.write(object, START_WALK_SPEED);
    write_word(object_slot::FRAME_TIMER.of(object), 0);
    let y = level_object::Y.read(object);
    routine_470_object::UNREAD_1.write(object, y);
    cpu.flags_move(y);
    cpu.charge(112 + 168 + 112 + 112 + 112 + 112 + 112 + 140 + 112);
    cpu.rts()
}
