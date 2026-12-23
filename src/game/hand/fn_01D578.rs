use crate::prelude::*;

const CRUISE_SPEED: u16 = 0x340;
const SPEED_UP_STEP: u16 = 8;
const SLOW_DOWN_STEP: u16 = 3;

fn negate(cpu: &Cpu, value: u16) -> u16 {
    let negated = value.wrapping_neg();
    cpu.flags_sub(0, value);
    negated
}

pub fn player_ground_speed_settle_to_cruise(cpu: &Cpu) -> Next {
    cpu.sync(0x01D578)?;

    let player = cpu.a[0].long();
    cpu.d[5].set_long(0);
    let speed = player_object_layout::GROUND_SPEED.read(player);
    cpu.d[1].set_long(u32::from(speed));
    cpu.flags_move(speed);
    if speed == 0 {
        cpu.charge(28 + 28 + 84 + 70 + 112);
        return cpu.rts();
    }
    cpu.charge(28 + 28 + 84 + 84);
    let mut magnitude = speed;
    if (speed as i16) < 0 {
        cpu.d[5].set_long(1);
        magnitude = negate(cpu, speed);
        cpu.d[1].set_long(u32::from(magnitude));
        cpu.charge(84 + 28 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.flags_cmp(magnitude, CRUISE_SPEED);
    if magnitude == CRUISE_SPEED {
        cpu.charge(56 + 70 + 112);
        return cpu.rts();
    }
    cpu.charge(56 + 56);

    cpu.sync(0x01D592)?;
    let mut settled;
    if magnitude as i16 > CRUISE_SPEED as i16 {
        settled = magnitude.wrapping_sub(SLOW_DOWN_STEP);
        cpu.flags_sub(magnitude, SLOW_DOWN_STEP);
        cpu.charge(70 + 28 + 56);
        if settled as i16 > CRUISE_SPEED as i16 {
            cpu.charge(70);
        } else {
            cpu.charge(56 + 56);
            settled = CRUISE_SPEED;
        }
    } else {
        settled = magnitude.wrapping_add(SPEED_UP_STEP);
        cpu.flags_add(magnitude, SPEED_UP_STEP);
        cpu.charge(56 + 28 + 56);
        if (settled as i16) <= CRUISE_SPEED as i16 {
            cpu.charge(70);
        } else {
            cpu.charge(56 + 56 + 70);
            settled = CRUISE_SPEED;
        }
    }
    cpu.charge(28);
    if cpu.d[5].long() != 0 {
        settled = negate(cpu, settled);
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_long(u32::from(settled));
    player_object_layout::GROUND_SPEED.write(player, settled);
    cpu.flags_move(settled);
    cpu.charge(84 + 112);
    cpu.rts()
}
