use crate::prelude::*;

const STATE_STEP: u8 = 4;
const NEXT_STATE_LAYER: u8 = 1;
const MOVE_VELOCITY_X: u16 = 0x400;
const MOVE_VELOCITY_Y: u16 = 0x80;

pub fn object_advance_state_and_move_right_down(cpu: &Cpu) -> Next {
    cpu.sync(0x0519B6)?;

    let object = cpu.a[0].long();
    let state = read_byte(object_slot::STATE.of(object));
    let next_state = state.wrapping_add(STATE_STEP);
    write_byte(object_slot::STATE.of(object), next_state);
    cpu.flags_add(state, STATE_STEP);

    object_slot::SCRIPT.write(object, ROUTINE_670_SPRITE_SCRIPT);
    object_slot::FRAME.write(object, 0);
    object_slot::LAYER.write(object, NEXT_STATE_LAYER);
    object_slot::VELOCITY_X.write(object, MOVE_VELOCITY_X);
    object_slot::VELOCITY_Y.write(object, MOVE_VELOCITY_Y);
    cpu.flags_move(MOVE_VELOCITY_Y);

    cpu.charge(70 + 112 + 168 + 112 + 112 + 112 + 112 + 112);
    cpu.rts()
}
