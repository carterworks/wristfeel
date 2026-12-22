use crate::prelude::*;

const PATROL_ROUTINE: u16 = 0x4F4;
const START_FRAME: u8 = 1;

pub fn chain_object_make_routine_4f4(cpu: &Cpu) -> Next {
    cpu.sync(0x034854)?;

    let source = cpu.a[0].long();
    let object = cpu.a[1].long();
    object_slot::ROUTINE.write(object, PATROL_ROUTINE);
    level_object::X.write(object, level_object::X.read(source));
    level_object::Y.write(object, level_object::Y.read(source));
    write_long(
        patrol_object::Y_MIN.of(object),
        read_long(patrol_object::Y_MIN.of(source)),
    );
    write_long(
        patrol_object::X_MAX.of(object),
        read_long(patrol_object::X_MAX.of(source)),
    );
    object_slot::FRAME.write(object, START_FRAME);
    cpu.flags_move(START_FRAME);
    cpu.charge(84 + 140 + 140 + 196 + 196 + 112 + 112);
    cpu.rts()
}
