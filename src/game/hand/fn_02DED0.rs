use crate::prelude::*;

const NEXT_SUBSTATE: u8 = 4;

pub fn object_set_velocity_from_handler_row(cpu: &Cpu) -> Next {
    cpu.sync(0x02DED0)?;

    let object = cpu.a[0].long();
    let row = cpu.a[2].long();
    object_slot::VELOCITY_X.write(object, handler_with_arguments_row::ARGUMENT_A.read(row));
    object_slot::VELOCITY_Y.write(object, handler_with_arguments_row::ARGUMENT_B.read(row));
    level_object::SUBSTATE.write(object, NEXT_SUBSTATE);
    cpu.flags_move(NEXT_SUBSTATE);

    cpu.charge(140 + 140 + 112 + 112);
    cpu.rts()
}
