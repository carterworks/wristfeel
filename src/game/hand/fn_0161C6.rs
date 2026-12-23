use crate::prelude::*;

const QUARTER_TURN: u8 = 0x40;
const HALF_TURN: u8 = 0x80;
const FACING_BIT: u8 = 0x01;
const MIRROR_BIT: u8 = 0x80;

pub fn object_facing_from_angle(cpu: &Cpu) -> Next {
    cpu.sync(0x0161C6)?;

    let object = cpu.a[0].long();
    let angle = rotating_object::ANGLE.read(object);
    let from_quarter = angle.wrapping_sub(QUARTER_TURN);
    cpu.d[0].set_long(u32::from(from_quarter));
    cpu.flags_sub(angle, QUARTER_TURN);
    cpu.charge(28 + 84 + 56);
    if from_quarter == 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    cpu.flags_cmp(from_quarter, HALF_TURN);
    cpu.charge(56 + 56);
    if from_quarter == HALF_TURN {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    cpu.flags_move(from_quarter);
    cpu.charge(56 + 28);
    let facing = object_slot::FACING.read(object);
    let flags = object_slot::FLAGS.read(object);
    if from_quarter & 0x80 != 0 {
        object_slot::FACING.write(object, facing & !FACING_BIT);
        object_slot::FLAGS.write(object, flags & !MIRROR_BIT);
        cpu.charge(56 + 140 + 140 + 70);
    } else {
        object_slot::FACING.write(object, facing | FACING_BIT);
        object_slot::FLAGS.write(object, flags | MIRROR_BIT);
        cpu.charge(70 + 140 + 140);
    }
    cpu.z.set(flags & MIRROR_BIT == 0);
    cpu.charge(112);
    cpu.rts()
}
