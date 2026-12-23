use crate::prelude::*;

const LAUNCH_KINDS: u8 = 3;
const LAUNCH_ROW_SHIFT: u8 = 5;
const ANGLE_ROUNDING: u8 = 0x10;
const DIRECTION_SHIFT: u8 = 5;
const FACING_BIT: u8 = 0x01;

fn quadruple(cpu: &Cpu, value: u16) -> u16 {
    let doubled = value.wrapping_add(value);
    let quadrupled = doubled.wrapping_add(doubled);
    cpu.flags_add(doubled, doubled);
    quadrupled
}

pub fn player_set_launch_velocity(cpu: &Cpu) -> Next {
    cpu.sync(0x017ECA)?;
    let player = cpu.a[0].long();
    let kind = cpu.d[5].byte();
    cpu.flags_cmp(kind, LAUNCH_KINDS);
    if kind < LAUNCH_KINDS {
        let row_offset = cpu.d[5].word() << LAUNCH_ROW_SHIFT;
        let row = PLAYER_LAUNCH_VELOCITY_TABLE.wrapping_add(sign_extended(row_offset));
        cpu.a[1].set_long(row);
        let rounded_angle = player_object_layout::MOVE_ANGLE
            .read(player)
            .wrapping_add(ANGLE_ROUNDING);
        let direction = u16::from(rounded_angle >> DIRECTION_SHIFT);
        let pair_offset = quadruple(cpu, direction);
        let pair = row.wrapping_add(sign_extended(pair_offset));
        let velocity_x = velocity_pair::X.read(pair);
        let velocity_y = velocity_pair::Y.read(pair);
        let velocity = u32::from(velocity_x) << 16 | u32::from(velocity_y);
        cpu.d[5].set_long(velocity);
        object_slot::VELOCITY_X.write(player, velocity_x);
        object_slot::VELOCITY_Y.write(player, velocity_y);
        cpu.flags_move(velocity);
        cpu.charge(
            56 + 56 + 84 + 42 + 70 + 56 + 28 + 84 + 56 + 42 + 70 + 28 + 28 + 126 + 112 + 112,
        );
        return cpu.rts();
    }

    cpu.a[1].set_long(PLAYER_FIXED_VELOCITY_TABLE);
    let fixed_index = cpu.d[5].word().wrapping_sub(u16::from(LAUNCH_KINDS));
    let pair_offset = quadruple(cpu, fixed_index);
    cpu.d[5].set_word(pair_offset);
    let pair = PLAYER_FIXED_VELOCITY_TABLE.wrapping_add(sign_extended(pair_offset));
    let mut velocity_x = velocity_pair::X.read(pair);
    let velocity_y = velocity_pair::Y.read(pair);
    cpu.charge(56 + 70 + 84 + 28 + 28 + 28 + 98 + 98 + 112);
    if player_object_layout::MOTION_FLAGS.read(player) & FACING_BIT != 0 {
        let mirrored = velocity_x.wrapping_neg();
        cpu.flags_sub(0, velocity_x);
        velocity_x = mirrored;
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_word(velocity_x);
    cpu.d[2].set_word(velocity_y);
    object_slot::VELOCITY_X.write(player, velocity_x);
    object_slot::VELOCITY_Y.write(player, velocity_y);
    cpu.flags_move(velocity_y);
    cpu.charge(84 + 84 + 112);
    cpu.rts()
}
