use crate::prelude::*;

pub fn part_objects_set_substate(cpu: &Cpu) -> Next {
    cpu.sync(0x03FCAE)?;

    let substate = cpu.d[0].byte();
    level_object::SUBSTATE.write(sign_extended(PART_OBJECT_0.read()), substate);
    level_object::SUBSTATE.write(sign_extended(PART_OBJECT_1.read()), substate);
    let last_part = sign_extended(PART_OBJECT_2.read());
    level_object::SUBSTATE.write(last_part, substate);
    cpu.a[3].set_long(last_part);
    cpu.flags_move(substate);

    cpu.charge(84 + 84 + 84 + 84 + 84 + 84 + 112);
    cpu.rts()
}
