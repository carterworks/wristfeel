use crate::prelude::*;

const SETTLED_STEP: u8 = 6;

pub fn player_aim_angle_ease(cpu: &Cpu) -> Next {
    cpu.sync(0x019C08)?;
    let player = cpu.a[0].long();
    let target = OBJECT_ANGLE_TARGET.read();
    let angle = player_object_layout::AIM_ANGLE.read(player);
    cpu.d[0].set_long(u32::from(target));
    cpu.flags_cmp(target, angle);
    cpu.charge(28 + 112 + 84);
    if target == angle {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(56);
    let hold = OBJECT_ANGLE_HOLD.read();
    cpu.flags_move(hold);
    cpu.charge(112);
    if hold != 0 {
        cpu.charge(56);
        if (hold as i8) < 0 {
            cpu.charge(70 + 112);
            return cpu.rts();
        }
        let counted = hold.wrapping_sub(1);
        OBJECT_ANGLE_HOLD.write(counted);
        cpu.flags_sub(hold, 1);
        cpu.charge(56 + 140 + 112);
        return cpu.rts();
    }
    cpu.charge(70);
    let turn = target.wrapping_sub(angle);
    cpu.flags_sub(target, angle);
    cpu.d[0].set_long(u32::from(turn));
    let mut distance = turn;
    cpu.flags_move(distance);
    cpu.charge(84 + 28 + 28);
    if (turn as i8) < 0 {
        distance = turn.wrapping_neg();
        cpu.flags_sub(0, turn);
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_long(u32::from(distance));
    cpu.sync(0x019C34)?;

    let player = cpu.a[0].long();
    let distance = cpu.d[1].byte();
    let step = OBJECT_ANGLE_STEP.read();
    cpu.flags_cmp(distance, step);
    if distance <= step {
        let settled = OBJECT_ANGLE_TARGET.read();
        player_object_layout::AIM_ANGLE.write(player, settled);
        OBJECT_ANGLE_STEP.write(SETTLED_STEP);
        cpu.flags_move(SETTLED_STEP);
        cpu.charge(112 + 70 + 168 + 140 + 112);
        return cpu.rts();
    }
    let mut signed_step = step;
    let turn = cpu.d[0].byte();
    cpu.flags_move(turn);
    cpu.charge(112 + 56 + 28 + 112 + 28);
    if (turn as i8) < 0 {
        signed_step = step.wrapping_neg();
        cpu.flags_sub(0, step);
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[5].set_long(u32::from(signed_step));
    let current = player_object_layout::AIM_ANGLE.read(player);
    let turned = current.wrapping_add(signed_step);
    player_object_layout::AIM_ANGLE.write(player, turned);
    cpu.flags_add(current, signed_step);
    cpu.charge(112 + 112);
    cpu.rts()
}
