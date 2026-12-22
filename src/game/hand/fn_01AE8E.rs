use crate::prelude::*;

const AIRBORNE_BIT: u8 = 0x02;
const FRICTION_STEP: u16 = 0x20;
const PAN_STEP: u16 = 4;

fn swap_d0_d2(cpu: &Cpu) {
    let held = cpu.d[0].long();
    cpu.d[0].set_long(cpu.d[2].long());
    cpu.d[2].set_long(held);
}

pub fn player_velocity_x_follow_pan(cpu: &Cpu) -> Next {
    cpu.sync(0x01AE8E)?;

    let player = cpu.a[0].long();
    let airborne = player_object_layout::MOTION_FLAGS.read(player) & AIRBORNE_BIT != 0;
    cpu.z.set(!airborne);
    if airborne {
        cpu.charge(112 + 70 + 112);
        return cpu.rts();
    }
    cpu.charge(112 + 56);

    cpu.sync(0x01AE96)?;
    let pan_mode = LEVEL_PAN_MODE.read();
    cpu.flags_move(pan_mode);
    cpu.charge(112);
    if pan_mode == 0 {
        let velocity = object_slot::VELOCITY_X.read(player);
        cpu.flags_move(velocity);
        cpu.charge(56 + 84);
        if velocity == 0 {
            cpu.charge(70 + 112);
            return cpu.rts();
        }
        let slowed;
        let crossed = if (velocity as i16) < 0 {
            slowed = velocity.wrapping_add(FRICTION_STEP);
            cpu.flags_add(velocity, FRICTION_STEP);
            cpu.charge(56 + 70 + 140);
            slowed as i16 >= 0
        } else {
            slowed = velocity.wrapping_sub(FRICTION_STEP);
            cpu.flags_sub(velocity, FRICTION_STEP);
            cpu.charge(56 + 56 + 140);
            (slowed as i16) < 0
        };
        object_slot::VELOCITY_X.write(player, slowed);
        if !crossed {
            cpu.charge(70 + 112);
            return cpu.rts();
        }
        object_slot::VELOCITY_X.write(player, 0);
        cpu.flags_move(0u16);
        cpu.charge(56 + 112 + 112);
        return cpu.rts();
    }

    let velocity = object_slot::VELOCITY_X.read(player);
    cpu.d[0].set_word(velocity);
    let pan_speed = LEVEL_PAN_SPEED.read();
    cpu.d[2].set_word(pan_speed);
    cpu.flags_move(pan_speed);
    cpu.charge(70 + 84 + 112);
    if pan_speed == 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(56);
    if (pan_speed as i16) < 0 {
        let stepped = velocity.wrapping_sub(PAN_STEP);
        cpu.flags_sub(velocity, PAN_STEP);
        cpu.d[0].set_word(stepped);
        cpu.flags_cmp(stepped, pan_speed);
        cpu.charge(70 + 28 + 28);
        if stepped as i16 > pan_speed as i16 {
            cpu.charge(70);
        } else {
            swap_d0_d2(cpu);
            cpu.charge(56 + 42);
        }
    } else {
        let stepped = velocity.wrapping_add(PAN_STEP);
        cpu.flags_add(velocity, PAN_STEP);
        cpu.d[0].set_word(stepped);
        cpu.flags_cmp(stepped, pan_speed);
        cpu.charge(56 + 28 + 28);
        if (stepped as i16) < pan_speed as i16 {
            cpu.charge(70);
        } else {
            swap_d0_d2(cpu);
            cpu.charge(56 + 42 + 70);
        }
    }
    let stored = cpu.d[0].word();
    object_slot::VELOCITY_X.write(player, stored);
    cpu.flags_move(stored);
    cpu.charge(84 + 112);
    cpu.rts()
}
