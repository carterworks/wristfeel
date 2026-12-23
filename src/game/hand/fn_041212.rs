use crate::prelude::*;

const PATROL_ROUTINE: u16 = 0x430;
const PATROL_X_MIN: u16 = 0x80;
const PATROL_X_MAX: u16 = 0x180;
const START_FRAME: u8 = 1;
const SIGNAL_PAIR_START: u16 = 0x0101;

pub fn object_become_routine_430(cpu: &Cpu) -> Next {
    cpu.sync(0x041212)?;

    let object = cpu.a[0].long();
    object_slot::ROUTINE.write(object, PATROL_ROUTINE);
    let y = level_object::Y.read(object);
    cpu.d[0].set_word(y);
    patrol_object::Y_MIN.write(object, y);
    patrol_object::Y_MAX.write(object, y);
    patrol_object::X_MIN.write(object, PATROL_X_MIN);
    patrol_object::X_MAX.write(object, PATROL_X_MAX);
    object_slot::FRAME.write(object, START_FRAME);
    cpu.flags_move(START_FRAME);
    cpu.charge(84 + 84 + 84 + 84 + 112 + 112 + 112);

    cpu.sync(0x041234)?;

    let object = cpu.a[0].long();
    cpu.d[0].set_long(0);
    level_object::TOUCH_FLAGS.write(object, 0);
    object_slot::STATE.write(object, 0);
    object_slot::FLAGS.write(object, 0);
    object_slot::TERRAIN_OFFSET.write(object, 0);
    object_slot::SIGNAL_FLAGS.write(object, SIGNAL_PAIR_START);
    cpu.flags_move(SIGNAL_PAIR_START);
    cpu.charge(28 + 84 + 84 + 84 + 84 + 112 + 112);
    cpu.rts()
}
