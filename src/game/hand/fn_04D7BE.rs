use crate::prelude::*;

const FIRST_ADVANCING_SUBSTATE: u8 = 2;
const FRAME_ADVANCE: u8 = 3;

pub fn object_frame_advance_by_substate(cpu: &Cpu) -> Next {
    cpu.sync(0x04D7BE)?;

    let object = cpu.a[0].long();
    let substate = level_object::SUBSTATE.read(object);
    if (substate as i8) < FIRST_ADVANCING_SUBSTATE as i8 {
        cpu.flags_cmp(substate, FIRST_ADVANCING_SUBSTATE);
        cpu.charge(112 + 70 + 112);
    } else {
        let frame = object_slot::FRAME.read(object);
        let advanced = frame.wrapping_add(FRAME_ADVANCE);
        object_slot::FRAME.write(object, advanced);
        cpu.flags_add(frame, FRAME_ADVANCE);
        cpu.charge(112 + 56 + 112 + 112);
    }
    cpu.rts()
}
