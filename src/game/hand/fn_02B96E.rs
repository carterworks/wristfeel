use crate::prelude::*;

const MOVING_ANIMATION: u16 = 2;
const MIRRORED: u8 = 0x80;
const VELOCITY_RIGHT_NO_Y: u32 = 0x0700_0000;
const VELOCITY_LEFT_NO_Y: u32 = 0xF900_0000;

pub fn routine_5b8_start_moving_x_700_by_side(cpu: &Cpu) -> Next {
    cpu.sync(0x02B96E)?;

    let object = cpu.a[0].long();
    object_slot::ANIMATION.write(object, MOVING_ANIMATION);
    object_slot::FRAME_INDEX.write(object, 0);

    if ROUTINE_5B8_SIDE_CHOICE.read() == 0 {
        routine_5b8_object::MIRROR_BIT.write(object, MIRRORED);
        write_long(object_slot::VELOCITY_X.of(object), VELOCITY_RIGHT_NO_Y);
        cpu.flags_move(VELOCITY_RIGHT_NO_Y);
        cpu.charge(112 + 112 + 84 + 56 + 112 + 168 + 112);
        return cpu.rts();
    }

    routine_5b8_object::MIRROR_BIT.write(object, 0);
    write_long(object_slot::VELOCITY_X.of(object), VELOCITY_LEFT_NO_Y);
    cpu.flags_move(VELOCITY_LEFT_NO_Y);
    cpu.charge(112 + 112 + 84 + 70 + 112 + 168 + 112);
    cpu.rts()
}
