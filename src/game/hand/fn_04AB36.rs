use crate::prelude::*;

const SWAY_SPEED: u16 = 0x100;
const SWAY_LEFT_FRAME_BIT: u8 = 0x08;
const BOB_LOWEST_ABOVE_ZONE_BOTTOM: u16 = 0x30;
const BOB_HIGHEST_ABOVE_ZONE_BOTTOM: u16 = 0x70;

fn reverse_velocity_y(cpu: &Cpu, object: u32) {
    let velocity_y = object_slot::VELOCITY_Y.read(object);
    let reversed = velocity_y.wrapping_neg();
    object_slot::VELOCITY_Y.write(object, reversed);
    cpu.flags_sub(0, velocity_y);
}

pub fn routine_11c_sway_and_bob_in_zone(cpu: &Cpu) -> Next {
    cpu.sync(0x04AB36)?;

    let object = cpu.a[0].long();
    let mut sway = SWAY_SPEED;
    cpu.flags_move(sway);
    let frame_low = frame_counter_layout::LOW_BYTE.read(FRAME_COUNTER.address);
    if frame_low & SWAY_LEFT_FRAME_BIT != 0 {
        sway = SWAY_SPEED.wrapping_neg();
        cpu.flags_sub(0, SWAY_SPEED);
        cpu.charge(56 + 112 + 56 + 28);
    } else {
        cpu.z.set(true);
        cpu.charge(56 + 112 + 70);
    }
    cpu.d[0].set_word(sway);

    cpu.sync(0x04AB44)?;

    object_slot::VELOCITY_X.write(object, sway);
    let zone = routine_11c_object::ZONE.read(object);
    cpu.a[1].set_long(zone);
    let y = level_object::Y.read(object);
    cpu.d[0].set_word(y);
    let zone_bottom = routine_11c_zone::Y_MAX.read(zone);
    cpu.charge(84 + 112 + 84 + 84 + 84);

    let turn_y;
    let reached = if object_slot::VELOCITY_Y.read(object) as i16 >= 0 {
        turn_y = zone_bottom.wrapping_sub(BOB_LOWEST_ABOVE_ZONE_BOTTOM);
        cpu.flags_sub(zone_bottom, BOB_LOWEST_ABOVE_ZONE_BOTTOM);
        cpu.charge(56 + 56 + 28);
        y as i16 >= turn_y as i16
    } else {
        turn_y = zone_bottom.wrapping_sub(BOB_HIGHEST_ABOVE_ZONE_BOTTOM);
        cpu.flags_sub(zone_bottom, BOB_HIGHEST_ABOVE_ZONE_BOTTOM);
        cpu.charge(70 + 56 + 28);
        (y as i16) <= turn_y as i16
    };
    cpu.d[1].set_word(turn_y);
    cpu.flags_cmp(y, turn_y);

    if !reached {
        cpu.charge(56 + 112);
        return cpu.rts();
    }
    reverse_velocity_y(cpu, object);
    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
