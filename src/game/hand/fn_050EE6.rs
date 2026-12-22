use crate::prelude::*;

pub fn player_action_state_set_high_ff(cpu: &Cpu) -> Next {
    cpu.sync(0x050EE6)?;

    player_action_state_layout::HIGH.write(PLAYER_ACTION_STATE.address, 0xFF);
    cpu.flags_move(0xFF_u8);

    cpu.charge(112 + 112);
    cpu.rts()
}
