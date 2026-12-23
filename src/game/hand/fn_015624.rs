use crate::prelude::*;

const LEVEL_ANGLE_LOW: u8 = 0x20;
const LEVEL_ANGLE_SPAN: u8 = 0xC0;
const PAD_LEFT_RIGHT: u8 = 0x0C;
const LAUNCH_HOLDS_FACING: u8 = 0x01;
const FACING_LEFT: u8 = 0x01;
const HALF_TURN: u8 = 0x80;
const ANGLE_SECTOR_SHIFT: u8 = 4;

fn angle_sector_offset(angle: u8) -> u16 {
    u16::from((angle >> ANGLE_SECTOR_SHIFT) * 2)
}

pub fn player_ground_speed_by_aim_angle(cpu: &Cpu) -> Next {
    cpu.sync(0x015624)?;
    let player = cpu.a[0].long();
    let angle = player_object_layout::AIM_ANGLE.read(player);
    cpu.d[0].set_byte(angle);
    let from_level = angle.wrapping_sub(LEVEL_ANGLE_LOW);
    cpu.d[1].set_long(u32::from(from_level));
    cpu.flags_sub(angle, LEVEL_ANGLE_LOW);
    cpu.flags_cmp(from_level, LEVEL_ANGLE_SPAN);
    cpu.charge(28 + 84 + 28 + 56 + 56);
    if from_level > LEVEL_ANGLE_SPAN {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    let left_right = u16::from(pad_state_bytes::HELD.read(PAD1_STATE.address) & PAD_LEFT_RIGHT);
    cpu.d[1].set_long(u32::from(left_right));
    cpu.flags_move(left_right);
    cpu.charge(56 + 84 + 56);
    if left_right != 0 {
        cpu.charge(70);
    } else {
        let launch_flags = player_object_layout::LAUNCH_FLAGS.read(player);
        cpu.z.set(launch_flags & LAUNCH_HOLDS_FACING == 0);
        cpu.charge(56 + 112);
        if launch_flags & LAUNCH_HOLDS_FACING != 0 {
            cpu.charge(70);
        } else {
            let motion_flags = player_object_layout::MOTION_FLAGS.read(player);
            cpu.z.set(motion_flags & FACING_LEFT == 0);
            player_object_layout::MOTION_FLAGS.write(player, motion_flags & !FACING_LEFT);
            cpu.flags_cmp(angle, HALF_TURN);
            cpu.charge(56 + 140 + 56);
            if angle < HALF_TURN {
                cpu.charge(70);
            } else {
                let cleared = player_object_layout::MOTION_FLAGS.read(player);
                cpu.z.set(cleared & FACING_LEFT == 0);
                player_object_layout::MOTION_FLAGS.write(player, cleared | FACING_LEFT);
                cpu.charge(56 + 140);
            }
        }
    }
    cpu.sync(0x01565A)?;
    let angle = cpu.d[0].byte();
    cpu.a[1].set_long(AIM_ANGLE_SPEED_LIMIT_TABLE);
    let limit_offset = angle_sector_offset(angle);
    cpu.d[1].set_word(limit_offset);
    let limit = read_word(AIM_ANGLE_SPEED_LIMIT_TABLE + u32::from(limit_offset));
    LEVEL_SCROLL_DELTA.write(limit);
    cpu.flags_move(limit);
    cpu.x.set(false);
    cpu.charge(84 + 28 + 98 + 28 + 154);
    cpu.sync(0x01566C)?;
    let player = cpu.a[0].long();
    let angle = cpu.d[0].byte();
    let step_offset = angle_sector_offset(angle);
    cpu.d[0].set_word(step_offset);
    cpu.a[1].set_long(AIM_ANGLE_SPEED_STEP_TABLE);
    let step = read_word(AIM_ANGLE_SPEED_STEP_TABLE + u32::from(step_offset));
    cpu.d[2].set_long(u32::from(step));
    let speed = player_object_layout::GROUND_SPEED.read(player);
    let limit = LEVEL_SCROLL_DELTA.read();
    cpu.d[0].set_word(limit);
    let mut new_speed = speed.wrapping_add(step);
    cpu.flags_add(speed, step);
    cpu.charge(28 + 56 + 98 + 28 + 84 + 98 + 84 + 84 + 28);
    if (new_speed as i16) < 0 {
        let negative_limit = limit.wrapping_neg();
        cpu.d[0].set_word(negative_limit);
        cpu.flags_sub(0, limit);
        cpu.flags_cmp(new_speed, negative_limit);
        cpu.charge(70 + 28 + 28);
        if new_speed as i16 >= negative_limit as i16 {
            cpu.charge(70);
        } else {
            new_speed = negative_limit;
            cpu.charge(56 + 28);
        }
    } else {
        cpu.flags_cmp(new_speed, limit);
        cpu.charge(56 + 28);
        if (new_speed as i16) <= limit as i16 {
            cpu.charge(70);
        } else {
            new_speed = limit;
            cpu.charge(56 + 28);
        }
    }
    cpu.d[1].set_word(new_speed);
    player_object_layout::GROUND_SPEED.write(player, new_speed);
    cpu.flags_move(new_speed);
    cpu.charge(84 + 112);
    cpu.rts()
}
