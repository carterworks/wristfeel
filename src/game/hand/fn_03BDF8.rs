use crate::prelude::*;

const TILE_BASE: u16 = 0x46C4;
const LAYER: u8 = 4;
const FIRST_STEP: u16 = 1;
const HIDDEN_FLAG: u8 = 0x02;
const BOTH_SIGNALS: u16 = 0x0101;

pub fn object_show_and_start_animation_with_signal(cpu: &Cpu) -> Next {
    cpu.sync(0x03BDF8)?;

    let object = cpu.a[0].long();
    object_slot::TILE_BASE.write(object, TILE_BASE);
    object_slot::SCRIPT.write(object, ROUTINE_5A0_SPRITE_SCRIPT);
    object_slot::LAYER.write(object, LAYER);
    object_slot::STEP_OFFSET.write(object, FIRST_STEP);
    object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) & !HIDDEN_FLAG);
    object_slot::SIGNAL_FLAGS.write(object, BOTH_SIGNALS);
    object_slot::FRAME_INDEX.write(object, 0);
    cpu.flags_move(0u8);

    cpu.charge(112 + 168 + 112 + 112 + 140 + 112 + 112 + 112);
    cpu.rts()
}
