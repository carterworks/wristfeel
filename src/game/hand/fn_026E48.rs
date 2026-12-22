use crate::prelude::*;

const START_TILE_BASE: u16 = 0x6508;
const START_LAYER: u8 = 4;
const START_FRAME: u8 = 0;
const START_ANIMATION: u16 = 6;
const RUNNING_STATE: u8 = 4;
const SCORE_RECORD: u16 = 1;
const START_RISE: u16 = 8;

pub fn routine_29c_start(cpu: &Cpu) -> Next {
    cpu.sync(0x026E48)?;

    let object = cpu.a[0].long();
    object_slot::SCRIPT.write(object, ROUTINE_490_SPRITE_SCRIPT);
    object_slot::TILE_BASE.write(object, START_TILE_BASE);
    object_slot::LAYER.write(object, START_LAYER);
    object_slot::FRAME.write(object, START_FRAME);
    object_slot::ANIMATION.write(object, START_ANIMATION);
    level_object::X_FRACTION.write(object, 0);
    cpu.flags_move(0u16);
    cpu.charge(70 + 168 + 112 + 112 + 112 + 112 + 112);

    cpu.sync(0x026F90)?;
    level_object::Y_FRACTION.write(object, 0);
    object_slot::VELOCITY_X.write(object, 0);
    object_slot::VELOCITY_Y.write(object, 0);
    write_byte(object_slot::STATE.of(object), RUNNING_STATE);
    routine_29c_object::SCORE_INDEX.write(object, SCORE_RECORD);
    let y = level_object::Y.read(object);
    let risen_y = y.wrapping_sub(START_RISE);
    level_object::Y.write(object, risen_y);
    cpu.flags_sub(y, START_RISE);
    routine_29c_object::STATE_FRAMES.write(object, 0);
    cpu.flags_move(0u16);
    cpu.charge(112 + 112 + 112 + 112 + 112 + 112 + 112 + 112);
    cpu.rts()
}
