use crate::prelude::*;

const IGNORES_SHARED_Y_BIT: u8 = 0x04;
const RESTING_SUBSTATE: u8 = 4;

pub fn object_raise_y_to_shared_value(cpu: &Cpu) -> Next {
    cpu.sync(0x019856)?;

    let object = cpu.a[0].long();
    let level_flag = player_object_layout::LEVEL_FLAG.read(object);
    cpu.z.set(level_flag & IGNORES_SHARED_Y_BIT == 0);
    if level_flag & IGNORES_SHARED_Y_BIT != 0 {
        cpu.charge(112 + 70 + 112);
        return cpu.rts();
    }

    let shared_y = read_word(GAMEPLAY_SHARED_VALUE.address);
    let y = player_object_layout::Y.read(object);
    cpu.d[0].set_word(shared_y);
    cpu.flags_cmp(shared_y, y);
    if shared_y <= y {
        cpu.charge(112 + 56 + 84 + 84 + 70 + 112);
        return cpu.rts();
    }

    player_object_layout::SUBSTATE.write(object, RESTING_SUBSTATE);
    player_object_layout::Y.write(object, shared_y);
    object_slot::VELOCITY_X.write(object, 0);
    object_slot::VELOCITY_Y.write(object, 0);
    cpu.flags_move(0u16);
    cpu.charge(112 + 56 + 84 + 84 + 56 + 112 + 84 + 168 + 112);
    cpu.rts()
}
