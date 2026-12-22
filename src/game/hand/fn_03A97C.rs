use crate::prelude::*;

const NEAR_SPEED_X: u16 = 0xFD00;
const FAR_SPEED_X: u16 = 0x0200;
const NEAR_SPEED_X_PAL: u16 = 0xFC67;
const FAR_SPEED_X_PAL: u16 = 0x0266;
const NEAR_DISTANCE: i16 = 0x40;

pub fn routine_590_jump_relative_to_target(cpu: &Cpu) -> Next {
    cpu.sync(0x03A97C)?;
    let object = cpu.a[0].long();
    let level = u16::from(DIFFICULTY_LEVEL.read());
    let level_offset = level + level;
    // add.w d0,d0 on a zero-extended byte never carries, so it leaves X clear.
    cpu.x.set(false);
    let pal = IS_PAL.read();
    let jump_table = if pal != 0 {
        ROUTINE_590_JUMP_VELOCITY_PAL_TABLE
    } else {
        ROUTINE_590_JUMP_VELOCITY_TABLE
    };
    cpu.a[3].set_long(jump_table);
    let velocity_y = read_word(jump_table + u32::from(level_offset));
    cpu.d[0].set_long(u32::from(velocity_y));
    object_slot::VELOCITY_Y.write(object, velocity_y);
    // The velocity write can land on is_pal, so the original reads it again here.
    let pal_speeds = IS_PAL.read();
    let near_speed = if pal_speeds != 0 {
        NEAR_SPEED_X_PAL
    } else {
        NEAR_SPEED_X
    };
    let far_speed = if pal_speeds != 0 {
        FAR_SPEED_X_PAL
    } else {
        FAR_SPEED_X
    };
    cpu.d[1].set_word(near_speed);
    cpu.d[2].set_word(far_speed);
    cpu.flags_move(if pal_speeds != 0 { far_speed } else { 0 });
    cpu.charge(28 + 84 + 28 + 56 + 84 + 98 + 84 + 56 + 56 + 84);
    if pal != 0 {
        cpu.charge(56 + 56);
    } else {
        cpu.charge(70);
    }
    if pal_speeds != 0 {
        cpu.charge(56 + 56 + 56);
    } else {
        cpu.charge(70);
    }
    cpu.sync(0x03A9B0)?;

    let object = cpu.a[0].long();
    let target_x = level_object::X.read(cpu.a[1].long());
    let self_x = level_object::X.read(object);
    let mut distance = target_x.wrapping_sub(self_x);
    cpu.x.set(target_x < self_x);
    let mut near_speed = cpu.d[1].word();
    let mut far_speed = cpu.d[2].word();
    cpu.charge(84 + 84);
    if (distance as i16) < 0 {
        let negated = distance.wrapping_neg();
        distance = negated;
        near_speed = near_speed.wrapping_neg();
        let negated_far = far_speed.wrapping_neg();
        cpu.x.set(far_speed != 0);
        far_speed = negated_far;
        cpu.charge(56 + 28 + 28 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[0].set_word(distance);
    cpu.d[2].set_word(far_speed);
    let mut speed_x = near_speed;
    cpu.charge(56);
    if (distance as i16) <= NEAR_DISTANCE {
        cpu.charge(70);
    } else {
        speed_x = far_speed;
        cpu.charge(56 + 28);
    }
    cpu.d[1].set_word(speed_x);
    object_slot::VELOCITY_X.write(object, speed_x);
    cpu.flags_move(speed_x);
    cpu.charge(84 + 112);
    cpu.rts()
}
