use crate::prelude::*;

const STATUS_BIT_6: u8 = 0x40;
const TILE_BASE_STEP: u16 = 0x6000;
const LAYER: u8 = 4;
const FIRST_FRAME: u8 = 0;
const NEXT_STATE: u8 = 4;
const FIRST_STEP: u16 = 1;
const FIRST_PHASE: u8 = 1;

pub fn routine_140_144_object_start(cpu: &Cpu) -> Next {
    cpu.sync(0x04A3C0)?;

    let object = cpu.a[0].long();
    write_byte(
        object_slot::STATUS.of(object),
        read_byte(object_slot::STATUS.of(object)) | STATUS_BIT_6,
    );
    object_slot::SCRIPT.write(object, ROUTINE_140_144_SPRITE_SCRIPT);
    let tile_base = object_slot::TILE_BASE.read(object);
    let shifted_tile_base = tile_base.wrapping_add(TILE_BASE_STEP);
    object_slot::TILE_BASE.write(object, shifted_tile_base);
    cpu.flags_add(tile_base, TILE_BASE_STEP);
    object_slot::LAYER.write(object, LAYER);
    object_slot::FRAME.write(object, FIRST_FRAME);
    cpu.flags_move(FIRST_FRAME);
    cpu.charge(140 + 168 + 140 + 112 + 112);

    cpu.sync(0x04A3E0)?;
    level_object::STATE.write(object, NEXT_STATE);
    object_slot::VELOCITY_X.write(object, 0);
    object_slot::VELOCITY_Y.write(object, 0);
    object_slot::STEP_OFFSET.write(object, FIRST_STEP);
    level_object::PHASE.write(object, FIRST_PHASE);
    object_slot::ANIMATION.write(object, 0);
    cpu.flags_move(0u16);
    cpu.charge(112 + 168 + 112 + 112 + 112 + 112);
    cpu.rts()
}
