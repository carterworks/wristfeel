use crate::prelude::*;

const DIRECTION_BITS: u8 = 0x0F;
const SPEED_INDEX_SHIFT: u8 = 8;

pub fn player_turn_aim_toward_pad(cpu: &Cpu) -> Next {
    cpu.sync(0x01B33A)?;
    let player = cpu.a[0].long();
    let direction = pad_state_bytes::HELD.read(PAD1_STATE.address) & DIRECTION_BITS;
    cpu.d[0].set_long(u32::from(direction));
    cpu.flags_move(direction);
    cpu.charge(28 + 84);
    let mut already_there = direction == 0;
    if already_there {
        cpu.charge(56);
    } else {
        cpu.a[1].set_long(PAD_DIRECTION_TURN_ANGLE_TABLE);
        let target = read_byte(PAD_DIRECTION_TURN_ANGLE_TABLE + u32::from(direction));
        cpu.d[2].set_long(u32::from(target));
        let angle = player_object_layout::AIM_ANGLE.read(player);
        cpu.flags_cmp(target, angle);
        cpu.charge(70 + 84 + 28 + 98 + 84);
        already_there = target == angle;
        if already_there {
            cpu.charge(70);
        } else {
            let turn = target.wrapping_sub(angle);
            cpu.flags_sub(target, angle);
            cpu.d[0].set_long(cpu.d[2].long() & 0xFFFF_FF00 | u32::from(turn));
            let mut distance = turn;
            cpu.charge(56 + 28 + 84 + 28 + 28);
            if (turn as i8) < 0 {
                distance = turn.wrapping_neg();
                cpu.flags_sub(0, turn);
                cpu.charge(56 + 28);
            } else {
                cpu.flags_move(distance);
                cpu.charge(70);
            }
            cpu.d[1].set_long(u32::from(distance));
        }
    }
    if already_there {
        cpu.charge(112);
        return cpu.rts();
    }
    cpu.sync(0x01B364)?;

    let player = cpu.a[0].long();
    let ground_speed = player_object_layout::GROUND_SPEED.read(player);
    let speed_index = ground_speed >> SPEED_INDEX_SHIFT;
    cpu.x.set(ground_speed >> (SPEED_INDEX_SHIFT - 1) & 1 != 0);
    cpu.d[4].set_word(speed_index);
    let step = read_byte(AIM_TURN_STEP_BY_SPEED_TABLE + u32::from(speed_index));
    let distance = cpu.d[1].byte();
    cpu.flags_cmp(distance, step);
    cpu.charge(84 + 42 + 112 + 28 + 98 + 28);
    if distance <= step {
        let target = cpu.d[2].byte();
        cpu.d[5].set_long(u32::from(step));
        player_object_layout::AIM_ANGLE.write(player, target);
        cpu.flags_move(target);
        cpu.charge(70 + 84 + 112);
        return cpu.rts();
    }
    let mut signed_step = step;
    cpu.charge(56 + 28);
    if (cpu.d[0].byte() as i8) < 0 {
        signed_step = step.wrapping_neg();
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[5].set_long(u32::from(signed_step));
    let angle = player_object_layout::AIM_ANGLE.read(player);
    let turned = angle.wrapping_add(signed_step);
    player_object_layout::AIM_ANGLE.write(player, turned);
    cpu.flags_add(angle, signed_step);
    cpu.charge(112 + 112);
    cpu.rts()
}
