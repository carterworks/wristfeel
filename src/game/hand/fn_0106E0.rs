use crate::prelude::*;

const STATE_TABLE_ENTRY_BYTES: u8 = 4;
const NEXT_STATE_FRAME: u8 = 2;

pub fn object_state_advance_frame_2(cpu: &Cpu) -> Next {
    cpu.sync(0x0106E0)?;

    let object = cpu.a[0].long();
    let state = level_object::STATE.read(object);
    let next_state = state.wrapping_add(STATE_TABLE_ENTRY_BYTES);
    level_object::STATE.write(object, next_state);
    object_slot::FRAME.write(object, NEXT_STATE_FRAME);

    // X survives from the addq on the state byte; the move.b to the frame sets the rest.
    cpu.x
        .set(u16::from(state) + u16::from(STATE_TABLE_ENTRY_BYTES) > 0xFF);
    cpu.flags_move(NEXT_STATE_FRAME);
    cpu.charge(70 + 112 + 112 + 112);
    cpu.rts()
}
