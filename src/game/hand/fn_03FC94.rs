use crate::prelude::*;

pub fn part_objects_set_state(cpu: &Cpu) -> Next {
    cpu.sync(0x03FC94)?;

    let state = cpu.d[0].byte();
    level_object::STATE.write(sign_extended(PART_OBJECT_0.read()), state);
    level_object::STATE.write(sign_extended(PART_OBJECT_1.read()), state);
    let last_part = sign_extended(PART_OBJECT_2.read());
    level_object::STATE.write(last_part, state);
    cpu.a[3].set_long(last_part);
    cpu.flags_move(state);

    cpu.charge(84 + 84 + 84 + 84 + 84 + 84 + 112);
    cpu.rts()
}
