use crate::prelude::*;

const HELD_BIT4: u8 = 0x10;
const RELEASED_SUBSTATE: u8 = 0x0C;
const RELEASED_MARK: u8 = 1;

pub fn player_check_held_bit4_released(cpu: &Cpu) -> Next {
    cpu.sync(0x01ADAC)?;

    let held = read_byte(PAD1_STATE.address);
    cpu.d[0].set_byte(held);

    if held & HELD_BIT4 != 0 {
        cpu.flags_move(held);
        cpu.z.set(false);
        cpu.charge(84 + 70 + 56 + 112);
        return cpu.rts();
    }

    let player = cpu.a[0].long();
    player_object_layout::SUBSTATE.write(player, RELEASED_SUBSTATE);
    player_object_layout::TERRAIN.write(player, RELEASED_MARK);
    cpu.flags_move(RELEASED_MARK);

    cpu.charge(84 + 70 + 70 + 112 + 112 + 112);
    cpu.rts()
}
