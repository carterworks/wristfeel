use crate::prelude::*;

const SPEED_FLOOR: u16 = 0x200;
const EXCESS_BAND_SHIFT: u8 = 7;
const LAST_BAND: u16 = 5;

pub fn ground_speed_slow_to_floor(cpu: &Cpu) -> Next {
    cpu.sync(0x019D08)?;

    let speed = player_object_layout::GROUND_SPEED.read(cpu.a[0].long());
    cpu.flags_cmp(speed, SPEED_FLOOR);
    if speed <= SPEED_FLOOR {
        cpu.charge(112 + 70 + 112);
        return cpu.rts();
    }

    let excess = speed.wrapping_sub(SPEED_FLOOR);
    let mut band = excess >> EXCESS_BAND_SHIFT;
    cpu.x.set(excess >> (EXCESS_BAND_SHIFT - 1) & 1 != 0);
    cpu.charge(112 + 56 + 28 + 84 + 56 + 42 + 98 + 56);
    if band <= LAST_BAND {
        cpu.flags_cmp(band, LAST_BAND);
        cpu.charge(70);
    } else {
        band = LAST_BAND;
        cpu.flags_move(u32::from(band));
        cpu.charge(56 + 28);
    }
    cpu.d[0].set_long(u32::from(band));
    cpu.sync(0x019D24)?;

    let table_offset = band + band;
    cpu.a[1].set_long(GROUND_SPEED_SLOWDOWN_TABLE);
    let step = read_word(GROUND_SPEED_SLOWDOWN_TABLE + u32::from(table_offset));
    cpu.d[0].set_long(u32::from(step));
    let old_speed = player_object_layout::GROUND_SPEED.read(cpu.a[0].long());
    let slowed = old_speed.wrapping_sub(step);
    player_object_layout::GROUND_SPEED.write(cpu.a[0].long(), slowed);
    cpu.flags_sub(old_speed, step);
    cpu.flags_cmp(slowed, SPEED_FLOOR);
    cpu.charge(28 + 84 + 98 + 112 + 112);
    if slowed >= SPEED_FLOOR {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    player_object_layout::GROUND_SPEED.write(cpu.a[0].long(), SPEED_FLOOR);
    cpu.flags_move(SPEED_FLOOR);
    cpu.charge(56 + 112 + 112);
    cpu.rts()
}
