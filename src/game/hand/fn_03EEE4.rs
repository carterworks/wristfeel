use crate::prelude::*;

const PLAYER_X_LIMIT: u16 = 0x2C0;
const HOLDING_PLAYER_STATE: u8 = 8;
const PAD_OVERRIDE_ON: u8 = 1;

pub fn object_hold_player_at_x_limit(cpu: &Cpu) -> Next {
    cpu.sync(0x03EEE4)?;

    // lea of an absolute short address sign-extends it, so a1 carries the high byte.
    cpu.a[1].set_long(short_address(PLAYER_OBJECT));
    let player_x = player_object_layout::X.read(cpu.a[1].long());
    cpu.flags_cmp(player_x, PLAYER_X_LIMIT);
    if (player_x as i16) < PLAYER_X_LIMIT as i16 {
        cpu.charge(70 + 56 + 112 + 70 + 112);
        return cpu.rts();
    }

    level_object::STATE.write(cpu.a[0].long(), HOLDING_PLAYER_STATE);
    player_object_layout::X.write(cpu.a[1].long(), PLAYER_X_LIMIT);
    object_slot::VELOCITY_X.write(cpu.a[1].long(), 0);
    object_slot::VELOCITY_Y.write(cpu.a[1].long(), 0);
    PAD_OVERRIDE_FLAG.write(PAD_OVERRIDE_ON);
    cpu.flags_move(PAD_OVERRIDE_ON);
    cpu.charge(70 + 56 + 112 + 56 + 112 + 112 + 168 + 112 + 112);
    cpu.rts()
}
