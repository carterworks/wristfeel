use crate::prelude::*;

const LIFT: u16 = 0x10;
const DROP: u16 = 4;

pub fn object_place_linked_object_above(cpu: &Cpu) -> Next {
    cpu.sync(0x036886)?;

    let object = cpu.a[0].long();
    let linked = sign_extended(object_slot::STATE_SCRATCH.read(object));
    cpu.a[1].set_long(linked);

    write_word(
        object_slot::POSITION_X.of(linked),
        read_word(object_slot::POSITION_X.of(object)),
    );
    write_word(
        object_slot::POSITION_Y.of(linked),
        read_word(object_slot::POSITION_Y.of(object)),
    );
    let lifted = read_word(object_slot::POSITION_Y.of(linked)).wrapping_sub(LIFT);
    let placed = lifted.wrapping_add(DROP);
    write_word(object_slot::POSITION_Y.of(linked), placed);
    cpu.flags_add(lifted, DROP);

    cpu.charge(84 + 140 + 140 + 140 + 112 + 112);
    cpu.rts()
}
