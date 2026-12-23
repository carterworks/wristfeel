use crate::prelude::*;

const DIRECTION_BITS: u8 = 0x0F;
const EIGHTH_TURN_BITS: u8 = 0xE0;
const AIMING_SUBSTATE: u8 = 2;

pub fn player_aim_from_pad_direction(cpu: &Cpu) -> Next {
    cpu.sync(0x01A26C)?;

    let player = cpu.a[0].long();
    let direction = u32::from(pad_state_bytes::HELD.read(PAD1_STATE.address) & DIRECTION_BITS);
    cpu.d[0].set_long(direction);
    cpu.charge(28 + 84);

    let angle;
    if direction == 0 {
        angle = player_object_layout::AIM_ANGLE.read(player) & EIGHTH_TURN_BITS;
        player_object_layout::AIM_ANGLE.write(player, angle);
        OBJECT_ANGLE_TARGET.write(angle);
        cpu.charge(70 + 140 + 168);
    } else {
        cpu.a[1].set_long(PAD_DIRECTION_ANGLE_TABLE);
        angle = read_byte(PAD_DIRECTION_ANGLE_TABLE + direction);
        cpu.d[2].set_byte(angle);
        OBJECT_ANGLE_TARGET.write(angle);
        player_object_layout::AIM_ANGLE.write(player, angle);
        cpu.charge(84 + 84 + 98 + 112 + 84);
    }
    player_object_layout::SUBSTATE.write(player, AIMING_SUBSTATE);
    cpu.flags_move(AIMING_SUBSTATE);
    cpu.charge(112 + 112);
    cpu.rts()
}
