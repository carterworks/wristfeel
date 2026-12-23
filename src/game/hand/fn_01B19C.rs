use crate::prelude::*;

const QUARTER_TURN: u8 = 0x40;
const SIDE_BIT: u8 = 0x01;

pub fn rotating_object_set_side_angle(cpu: &Cpu) -> Next {
    cpu.sync(0x01B19C)?;

    let object = cpu.a[0].long();
    let angle = rotating_object::ANGLE.read(object);
    let side_flags = rotating_object::SIDE_FLAGS.read(object);
    let side_angle;
    if (TURN_DIRECTION.read() as i8) < 0 {
        rotating_object::SIDE_FLAGS.write(object, side_flags & !SIDE_BIT);
        side_angle = angle.wrapping_add(QUARTER_TURN);
        cpu.flags_add(angle, QUARTER_TURN);
        cpu.charge(84 + 84 + 56 + 140 + 56 + 84 + 112);
    } else {
        rotating_object::SIDE_FLAGS.write(object, side_flags | SIDE_BIT);
        side_angle = angle.wrapping_sub(QUARTER_TURN);
        cpu.flags_sub(angle, QUARTER_TURN);
        cpu.charge(84 + 84 + 70 + 140 + 56 + 84 + 112);
    }
    cpu.d[0].set_byte(side_angle);
    rotating_object::SIDE_ANGLE.write(object, side_angle);
    cpu.flags_move(side_angle);
    cpu.rts()
}
