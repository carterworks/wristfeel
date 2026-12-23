use crate::prelude::*;

const SLOPE_CLASS_8_STATE: u8 = 0x21;
const SUBSTATE_COUNTING: u8 = 1;

pub fn terrain_slope_class_8_set_object_state_21(cpu: &Cpu) -> Next {
    cpu.sync(0x0417BC)?;

    let player = cpu.a[1].long();
    player_object_layout::STATE.write(player, SLOPE_CLASS_8_STATE);
    player_object_layout::SUBSTATE.write(player, 0);
    let countdown = level_object::CONTACT_COUNTDOWN.read(cpu.a[0].long());
    cpu.flags_move(countdown);

    if countdown == 0 {
        cpu.charge(70 + 112 + 112 + 84 + 56 + 112);
        return cpu.rts();
    }

    player_object_layout::SUBSTATE.write(player, SUBSTATE_COUNTING);
    cpu.flags_move(SUBSTATE_COUNTING);
    cpu.charge(70 + 112 + 112 + 84 + 70 + 112 + 112);
    cpu.rts()
}
