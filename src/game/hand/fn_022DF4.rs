use crate::prelude::*;

const NEXT_STATE: u8 = 6;
const TILE_BASE: u16 = 0x64B7;
const HIDDEN_BIT: u8 = 0x02;
const FIRST_STEP: u16 = 0x0C;
const SIGNALS: u16 = 0x0303;
const LAYER: u8 = 1;

pub fn routine_1f4_object_appear(cpu: &Cpu) -> Next {
    cpu.sync(0x022DF4)?;

    let object = cpu.a[0].long();
    level_object::STATE.write(object, NEXT_STATE);
    object_slot::SCRIPT.write(object, ROUTINE_1F4_SPRITE_SCRIPT);
    object_slot::TILE_BASE.write(object, TILE_BASE);
    cpu.flags_move(TILE_BASE);
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags & !HIDDEN_BIT);
    // Z is the bit test of the bclr, made before the hidden bit is cleared.
    cpu.z.set(flags & HIDDEN_BIT == 0);
    cpu.charge(70 + 112 + 168 + 112 + 140);

    cpu.sync(0x022EF0)?;
    object_slot::STEP_OFFSET.write(object, FIRST_STEP);
    object_slot::SIGNAL_FLAGS.write(object, SIGNALS);
    object_slot::ANIMATION.write(object, 0);
    object_slot::FRAME_INDEX.write(object, 0);
    object_slot::LAYER.write(object, LAYER);
    cpu.flags_move(LAYER);
    cpu.charge(112 + 112 + 112 + 112 + 112 + 112);
    cpu.rts()
}
