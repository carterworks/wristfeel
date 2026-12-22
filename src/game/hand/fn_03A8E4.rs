use crate::prelude::*;

fn set_part_state(cpu: &Cpu, part_object: u16) {
    cpu.a[3].set_long(sign_extended(part_object));
    level_object::STATE.write(cpu.a[3].long(), cpu.d[0].byte());
}

pub fn linked_part_objects_set_state(cpu: &Cpu) -> Next {
    cpu.sync(0x03A8E4)?;

    set_part_state(cpu, LINKED_PART_OBJECT_2.read());
    set_part_state(cpu, LINKED_PART_OBJECT_3.read());
    set_part_state(cpu, LINKED_PART_OBJECT_0.read());
    set_part_state(cpu, LINKED_PART_OBJECT_1.read());
    cpu.flags_move(cpu.d[0].byte());
    cpu.charge(8 * 84 + 112);
    cpu.rts()
}
