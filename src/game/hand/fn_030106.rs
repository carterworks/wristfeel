use crate::prelude::*;

const HANDOVER_ROUTINE: u16 = 0x010C;

pub fn object_hand_linked_to_routine_10c(cpu: &Cpu) -> Next {
    cpu.sync(0x030106)?;

    let object = cpu.a[0].long();
    let link = linked_object_layout::LINKED_OBJECT.read(object);

    if link == 0 {
        cpu.flags_move(link);
        cpu.charge(84 + 56 + 112);
        return cpu.rts();
    }

    let linked = sign_extended(link);
    object_slot::ROUTINE.write(linked, HANDOVER_ROUTINE);
    linked_object_layout::LINKED_OBJECT.write(object, 0);
    cpu.a[1].set_long(linked);
    cpu.flags_move(0u16);

    cpu.charge(84 + 70 + 84 + 84 + 112 + 112);
    cpu.rts()
}
