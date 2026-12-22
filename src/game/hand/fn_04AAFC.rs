use crate::prelude::*;

const SWAY_SPEED: u16 = 0x100;
const SWAY_LEFT_FRAME_BIT: u8 = 0x04;
const BOB_LOWEST_BELOW_ZONE_TOP: u16 = 0x40;

pub fn routine_11c_sway_and_bob_below_zone_top(cpu: &Cpu) -> Next {
    cpu.sync(0x04AAFC)?;
    let mut sway = SWAY_SPEED;
    let frame_low = frame_counter_layout::LOW_BYTE.read(FRAME_COUNTER.address);
    if frame_low & SWAY_LEFT_FRAME_BIT != 0 {
        sway = SWAY_SPEED.wrapping_neg();
        cpu.flags_sub(0, SWAY_SPEED);
        cpu.charge(56 + 112 + 56 + 28);
    } else {
        cpu.flags_move(sway);
        cpu.z.set(true);
        cpu.charge(56 + 112 + 70);
    }
    cpu.d[0].set_word(sway);
    cpu.sync(0x04AB0A)?;

    let object = cpu.a[0].long();
    object_slot::VELOCITY_X.write(object, cpu.d[0].word());
    let zone = routine_11c_object::ZONE.read(object);
    cpu.a[1].set_long(zone);
    let y = read_word(object_slot::POSITION_Y.of(object));
    cpu.d[0].set_word(y);
    let zone_top = routine_11c_zone::Y_MIN.read(zone);
    let velocity_y = object_slot::VELOCITY_Y.read(object);
    cpu.charge(84 + 112 + 84 + 84 + 84);

    let turn_y;
    let reached = if velocity_y as i16 > 0 {
        turn_y = zone_top.wrapping_add(BOB_LOWEST_BELOW_ZONE_TOP);
        // addi sets X like C
        cpu.x
            .set((u32::from(zone_top) + u32::from(BOB_LOWEST_BELOW_ZONE_TOP)) >> 16 != 0);
        cpu.charge(70 + 56 + 28);
        y as i16 >= turn_y as i16
    } else {
        turn_y = zone_top;
        cpu.charge(56 + 28);
        (y as i16) <= turn_y as i16
    };
    cpu.d[1].set_word(turn_y);

    if !reached {
        cpu.flags_cmp(y, turn_y);
        cpu.charge(56 + 112);
        return cpu.rts();
    }
    let reversed = velocity_y.wrapping_neg();
    object_slot::VELOCITY_Y.write(object, reversed);
    cpu.flags_sub(0, velocity_y);
    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
