use crate::prelude::*;

const START_TILE_BASE: u16 = 0x6508;
const START_LAYER: u8 = 2;
const TERRAIN_OFFSET: u8 = 1;
const STATUS_HIGH_BIT_2: u8 = 0x04;
const SCORE_RECORD: u16 = 1;
const RUNNING_STATE: u8 = 4;
const RUNNING_FRAME: u8 = 2;

pub fn routine_490_start(cpu: &Cpu) -> Next {
    cpu.sync(0x02738C)?;

    let object = cpu.a[0].long();
    object_slot::SCRIPT.write(object, ROUTINE_490_SPRITE_SCRIPT);
    object_slot::TILE_BASE.write(object, START_TILE_BASE);
    object_slot::LAYER.write(object, START_LAYER);
    object_slot::TERRAIN_OFFSET.write(object, TERRAIN_OFFSET);
    let old_status = read_byte(object_slot::STATUS.of(object));
    write_byte(
        object_slot::STATUS.of(object),
        old_status | STATUS_HIGH_BIT_2,
    );
    routine_490_object::SCORE_INDEX.write(object, SCORE_RECORD);
    cpu.flags_move(SCORE_RECORD);
    cpu.charge(70 + 168 + 112 + 112 + 112 + 140 + 112);

    cpu.sync(0x0275B2)?;

    object_slot::VELOCITY_X.write(object, 0);
    object_slot::VELOCITY_Y.write(object, 0);
    level_object::X_FRACTION.write(object, 0);
    level_object::Y_FRACTION.write(object, 0);
    write_byte(object_slot::STATE.of(object), RUNNING_STATE);
    object_slot::FRAME.write(object, RUNNING_FRAME);
    cpu.flags_move(RUNNING_FRAME);
    cpu.charge(168 + 112 + 112 + 112 + 112 + 112);
    cpu.rts()
}
