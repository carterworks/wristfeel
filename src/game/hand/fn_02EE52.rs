use crate::prelude::*;

pub fn side_parts_set_state(cpu: &Cpu) -> Next {
    cpu.sync(0x02EE52)?;

    let state = cpu.d[0].byte();
    let right_part = sign_extended(SIDE_PART_RIGHT_OBJECT.read());
    write_byte(object_slot::STATE.of(right_part), state);
    // Read only now: the store above may itself land on the left pointer.
    let left_part = sign_extended(SIDE_PART_LEFT_OBJECT.read());
    write_byte(object_slot::STATE.of(left_part), state);
    cpu.a[4].set_long(right_part);
    cpu.a[5].set_long(left_part);
    cpu.flags_move(state);

    cpu.charge(84 + 84 + 84 + 84 + 112);
    cpu.rts()
}
