use crate::prelude::*;

const FRAME_PHASE_MASK: u16 = 7;

pub fn object_pick_substate_and_facing_by_frame(cpu: &Cpu) -> Next {
    cpu.sync(0x043BCC)?;

    let object = cpu.a[0].long();
    let phase = FRAME_COUNTER.read() & FRAME_PHASE_MASK;
    cpu.d[1].set_word(phase);
    object_slot::FACING.write(
        object,
        read_byte(FRAME_PHASE_FACING_TABLE + u32::from(phase)),
    );
    let substate = read_byte(FRAME_PHASE_SUBSTATE_TABLE + u32::from(phase));
    level_object::SUBSTATE.write(object, substate);
    cpu.flags_move(substate);

    cpu.charge(84 + 56 + 154 + 154 + 112);
    cpu.rts()
}
