use crate::prelude::*;

const ADVANCE_REQUEST: u8 = 2;

pub fn level_object_set_a_y_high_byte(cpu: &Cpu) -> Next {
    cpu.sync(0x05844A)?;

    object_pair_position_layout::FLAG.write(OBJECT_PAIR_POSITION.address, ADVANCE_REQUEST);
    cpu.flags_move(ADVANCE_REQUEST);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
