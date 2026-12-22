use crate::prelude::*;

const NEAR_MARGIN: u16 = 0x20;
const FAR_MARGIN: u32 = 0x60;
const STATE_AT_TARGET: u16 = 0x0904;

fn enter_state_at_target(cpu: &Cpu, player: u32) {
    write_word(level_object::STATE.of(player), STATE_AT_TARGET);
    cpu.flags_move(STATE_AT_TARGET);
}

pub fn player_set_state_904_at_pan_target(cpu: &Cpu) -> Next {
    cpu.sync(0x016DC8)?;

    let player = cpu.a[0].long();
    let pan_mode = LEVEL_PAN_MODE.read();
    cpu.flags_move(pan_mode);
    if pan_mode == 0 {
        cpu.charge(112 + 70 + 112);
        return cpu.rts();
    }
    if (pan_mode as i16) < 0 {
        cpu.d[5].set_long(FAR_MARGIN);
        cpu.flags_move(FAR_MARGIN);
        cpu.charge(112 + 84 + 70 + 28 + 70);
    } else {
        cpu.d[5].set_long(u32::from(NEAR_MARGIN));
        let pan_speed = LEVEL_PAN_SPEED.read();
        cpu.flags_move(pan_speed);
        if (pan_speed as i16) < 0 {
            let target = LEVEL_PAN_TARGET_X.read();
            let far_edge = target.wrapping_add(NEAR_MARGIN);
            cpu.d[0].set_word(far_edge);
            let x = level_object::X.read(player);
            cpu.d[1].set_word(x);
            cpu.flags_add(target, NEAR_MARGIN);
            cpu.flags_cmp(x, far_edge);
            if x > far_edge {
                cpu.charge(112 + 84 + 56 + 28 + 112 + 70 + 112 + 28 + 84 + 28 + 70 + 112);
                return cpu.rts();
            }
            enter_state_at_target(cpu, player);
            cpu.charge(112 + 84 + 56 + 28 + 112 + 70 + 112 + 28 + 84 + 28 + 56 + 70 + 112 + 112);
            return cpu.rts();
        }
        cpu.charge(112 + 84 + 56 + 28 + 112 + 56);
    }

    let margin = cpu.d[5].word();
    let target = LEVEL_PAN_TARGET_X.read();
    let near_edge = target.wrapping_sub(margin);
    cpu.d[0].set_word(near_edge);
    let x = level_object::X.read(player);
    cpu.d[1].set_word(x);
    cpu.flags_sub(target, margin);
    cpu.flags_cmp(x, near_edge);
    if x < near_edge {
        cpu.charge(112 + 28 + 84 + 28 + 70 + 112);
        return cpu.rts();
    }
    enter_state_at_target(cpu, player);
    cpu.charge(112 + 28 + 84 + 28 + 56 + 70 + 112 + 112);
    cpu.rts()
}
