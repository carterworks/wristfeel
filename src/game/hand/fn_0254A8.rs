use crate::prelude::*;

const NEXT_SUBSTATE: u8 = 0x14;

pub fn object_delay_then_substate_14(cpu: &Cpu) -> Next {
    cpu.sync(0x0254A8)?;

    let object = cpu.a[0].long();
    let delay = object_slot::DELAY_FRAMES.read(object);
    let remaining = delay.wrapping_sub(1);
    object_slot::DELAY_FRAMES.write(object, remaining);
    if remaining != 0 {
        cpu.flags_sub(delay, 1);
        cpu.charge(70 + 112 + 70 + 112);
    } else {
        // X survives from the subq; the move.b sets the other flags.
        cpu.x.set(false);
        level_object::SUBSTATE.write(object, NEXT_SUBSTATE);
        cpu.flags_move(NEXT_SUBSTATE);
        cpu.charge(70 + 112 + 56 + 112 + 112);
    }
    cpu.rts()
}
