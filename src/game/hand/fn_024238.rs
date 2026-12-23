use crate::prelude::*;

const HIDDEN_BIT: u8 = 0x02;
const TILE_BASE_STEP: u16 = 0x6000;
const LAYER: u8 = 2;
const FIRST_STATE: u8 = 4;
const RESUME_STATE: u8 = 0x14;
const SCORE_INDEX: u16 = 2;

pub fn routine_420_init(cpu: &Cpu) -> Next {
    cpu.sync(0x024238)?;

    let object = cpu.a[0].long();
    object_slot::SCRIPT.write(object, ROUTINE_420_SPRITE_SCRIPT);
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags & !HIDDEN_BIT);
    let tile_base = object_slot::TILE_BASE.read(object);
    let moved_tile_base = tile_base.wrapping_add(TILE_BASE_STEP);
    object_slot::TILE_BASE.write(object, moved_tile_base);
    // X is the carry out of addi.w; the moves after it leave X alone.
    cpu.x
        .set((u32::from(tile_base) + u32::from(TILE_BASE_STEP)) >> 16 != 0);
    routine_420_object::FRAME_COUNT.write(object, 0);
    object_slot::LAYER.write(object, LAYER);
    write_byte(object_slot::STATE.of(object), FIRST_STATE);
    cpu.flags_move(FIRST_STATE);
    cpu.charge(70 + 168 + 140 + 140 + 112 + 112 + 112);

    cpu.sync(0x02439A)?;
    routine_420_object::RESUME_STATE.write(object, RESUME_STATE);
    routine_420_object::SCORE_INDEX.write(object, SCORE_INDEX);
    routine_420_object::HOME_X.write(object, level_object::X.read(object));
    routine_420_object::HOME_Y.write(object, level_object::Y.read(object));
    routine_420_object::FRAME_STEP.write(object, 0);
    let saved_tile_base = object_slot::TILE_BASE.read(object);
    routine_420_object::SAVED_TILE_BASE.write(object, saved_tile_base);
    cpu.flags_move(saved_tile_base);
    cpu.charge(112 + 112 + 140 + 140 + 112 + 140 + 112);
    cpu.rts()
}
