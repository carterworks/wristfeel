use crate::prelude::*;

const DRAG_STEP: u16 = 8;
const RISE_STEP: u16 = 8;
const FAST_FALL: u16 = 0x100;
const MAX_RISE: u16 = 0xFE00;
const RISE_BLOCKED_BIT: u8 = 0x08;
const BRAKE_INDEX_SHIFT: u8 = 8;

pub fn player_velocity_drag_and_rise(cpu: &Cpu) -> Next {
    cpu.sync(0x0197D8)?;
    let player = cpu.a[0].long();
    let velocity_x = object_slot::VELOCITY_X.read(player);
    cpu.flags_move(velocity_x);
    cpu.charge(84);
    if velocity_x == 0 {
        cpu.charge(70);
    } else if velocity_x as i16 > 0 {
        let slowed = velocity_x.wrapping_sub(DRAG_STEP);
        object_slot::VELOCITY_X.write(player, slowed);
        cpu.flags_sub(velocity_x, DRAG_STEP);
        cpu.charge(56 + 70 + 112);
        if slowed as i16 >= 0 {
            cpu.charge(70);
        } else {
            object_slot::VELOCITY_X.write(player, 0);
            cpu.flags_move(0u16);
            cpu.charge(56 + 112);
        }
    } else {
        let slowed = velocity_x.wrapping_add(DRAG_STEP);
        object_slot::VELOCITY_X.write(player, slowed);
        cpu.flags_add(velocity_x, DRAG_STEP);
        cpu.charge(56 + 56 + 112);
        if (slowed as i16) < 0 {
            cpu.charge(70);
        } else {
            object_slot::VELOCITY_X.write(player, 0);
            cpu.flags_move(0u16);
            cpu.charge(56 + 112 + 70);
        }
    }
    let level_flag = player_object_layout::LEVEL_FLAG.read(player);
    cpu.z.set(level_flag & RISE_BLOCKED_BIT == 0);
    if level_flag & RISE_BLOCKED_BIT != 0 {
        cpu.charge(112 + 70 + 112);
        return cpu.rts();
    }
    cpu.charge(112 + 56);
    cpu.sync(0x019802)?;

    let player = cpu.a[0].long();
    let velocity_y = object_slot::VELOCITY_Y.read(player);
    cpu.d[0].set_word(velocity_y);
    cpu.flags_cmp(velocity_y, FAST_FALL);
    if velocity_y as i16 > FAST_FALL as i16 {
        let brake_index = velocity_y >> BRAKE_INDEX_SHIFT;
        let brake_offset = brake_index + brake_index;
        cpu.flags_add(brake_index, brake_index);
        cpu.a[1].set_long(PLAYER_FALL_BRAKE_TABLE);
        let brake = read_word(PLAYER_FALL_BRAKE_TABLE + u32::from(brake_offset));
        cpu.d[0].set_word(brake);
        let current = object_slot::VELOCITY_Y.read(player);
        let braked = current.wrapping_sub(brake);
        object_slot::VELOCITY_Y.write(player, braked);
        cpu.flags_sub(current, brake);
        cpu.charge(84 + 56 + 70 + 42 + 112 + 28 + 84 + 98 + 112 + 112);
        return cpu.rts();
    }
    let risen = velocity_y.wrapping_sub(RISE_STEP);
    object_slot::VELOCITY_Y.write(player, risen);
    cpu.flags_sub(velocity_y, RISE_STEP);
    cpu.flags_cmp(risen, MAX_RISE);
    if risen as i16 > MAX_RISE as i16 {
        cpu.charge(84 + 56 + 56 + 112 + 112 + 70 + 112);
        return cpu.rts();
    }
    object_slot::VELOCITY_Y.write(player, MAX_RISE);
    cpu.flags_move(MAX_RISE);
    cpu.charge(84 + 56 + 56 + 112 + 112 + 56 + 112 + 112);
    cpu.rts()
}
