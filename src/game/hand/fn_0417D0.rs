use crate::prelude::*;

const PLAYER_VALUE: u8 = 9;
const TOUCH_BIT_0: u8 = 0x01;
const NEXT_PHASE: u8 = 1;

pub fn terrain_slope_class_13_set_player_substate_9(cpu: &Cpu) -> Next {
    cpu.sync(0x0417D0)?;

    let object = cpu.a[0].long();
    let player = cpu.a[1].long();
    player_object_layout::INTERACTION_MODE.write(player, 0);
    player_object_layout::SUBSTATE.write(player, PLAYER_VALUE);
    level_object::TOUCH_FLAGS.write(
        object,
        level_object::TOUCH_FLAGS.read(object) & !TOUCH_BIT_0,
    );

    let countdown = level_object::CONTACT_COUNTDOWN.read(object);
    let remaining = countdown.wrapping_sub(1);
    level_object::CONTACT_COUNTDOWN.write(object, remaining);
    cpu.flags_sub(countdown, 1);
    if countdown > 1 {
        cpu.charge(70 + 112 + 112 + 140 + 112 + 56 + 112);
        return cpu.rts();
    }

    level_object::CONTACT_COUNTDOWN.write(object, 0);
    level_object::PHASE.write(object, NEXT_PHASE);
    cpu.flags_move(NEXT_PHASE);
    cpu.charge(70 + 112 + 112 + 140 + 112 + 70 + 112 + 112 + 112);
    cpu.rts()
}
