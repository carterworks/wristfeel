use crate::prelude::*;

const SMALLEST_RADIUS: u16 = 0x10;
const RADIUS_PER_ENTRY_SHIFT: u8 = 2;
const PAN_TARGET_MIDDLE_X: i16 = 0x100;

pub fn orbit_set_pan_speed_from_radius(cpu: &Cpu) -> Next {
    cpu.sync(0x04140A)?;

    let entry = ORBIT_RADIUS.read().wrapping_sub(SMALLEST_RADIUS) >> RADIUS_PER_ENTRY_SHIFT;
    let entry_offset = entry * 2;
    let mut speed = read_word(ORBIT_PAN_SPEED_TABLE + u32::from(entry_offset));
    // X comes from add.w d0,d0 on a value lsr.w has already halved, so it never carries.
    cpu.x.set(false);
    cpu.charge(84 + 56 + 70 + 28 + 98 + 140 + 112 + 112);

    if (LEVEL_PAN_TARGET_X.read() as i16) < PAN_TARGET_MIDDLE_X {
        speed = speed.wrapping_neg();
        cpu.x.set(speed != 0);
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }

    cpu.d[0].set_word(speed);
    LEVEL_PAN_SPEED.write(speed);
    cpu.flags_move(speed);
    cpu.rts()
}
