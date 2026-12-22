use crate::prelude::*;

const START_TILE_BASE: u16 = 0x63F0;
const START_LAYER: u8 = 3;
const SCORE_RECORD: u16 = 0x23;
const RUNNING_STATE: u8 = 4;
const RESUME_STATE: u8 = 0x2C;

pub fn routine_494_start(cpu: &Cpu) -> Next {
    cpu.sync(0x02A0AE)?;

    let object = cpu.a[0].long();
    object_slot::SCRIPT.write(object, ROUTINE_494_SPRITE_SCRIPT);
    object_slot::TILE_BASE.write(object, START_TILE_BASE);
    object_slot::LAYER.write(object, START_LAYER);
    object_slot::TERRAIN_OFFSET.write(object, 0);
    state_timer_object::SCORE_INDEX.write(object, SCORE_RECORD);
    cpu.flags_move(SCORE_RECORD);
    cpu.charge(70 + 168 + 112 + 112 + 112 + 112);

    cpu.sync(0x02A4C2)?;

    object_slot::VELOCITY_X.write(object, 0);
    object_slot::VELOCITY_Y.write(object, 0);
    level_object::X_FRACTION.write(object, 0);
    level_object::Y_FRACTION.write(object, 0);
    write_byte(object_slot::STATE.of(object), RUNNING_STATE);
    state_timer_object::RESUME_STATE.write(object, RESUME_STATE);
    counted_group_object::AGE_FRAMES.write(object, 0);
    cpu.flags_move(0u16);
    cpu.charge(168 + 112 + 112 + 112 + 112 + 112 + 112);
    cpu.rts()
}
