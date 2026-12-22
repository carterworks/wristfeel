use crate::prelude::*;

const NO_ZONE: u8 = 0;
const ZONE_TABLE_INDEX_BASE: u8 = 8;

fn return_inside(cpu: &Cpu, inside: u16) {
    cpu.d[0].set_long(u32::from(inside));
    cpu.flags_move(inside);
}

pub fn routine_11c_pick_zone_and_test_inside(cpu: &Cpu) -> Next {
    cpu.sync(0x04AA62)?;

    let object = cpu.a[0].long();
    let x_column = read_byte(level_object::X.of(object));
    let zone_entry = read_byte(ROUTINE_11C_ZONE_BY_X_TABLE + u32::from(x_column));
    cpu.d[1].set_long(0);
    cpu.charge(28 + 28 + 84 + 98);
    if zone_entry == NO_ZONE {
        return_inside(cpu, 0);
        cpu.charge(70 + 56 + 112);
        return cpu.rts();
    }

    let zone_offset = u32::from(zone_entry.wrapping_sub(ZONE_TABLE_INDEX_BASE));
    cpu.d[0].set_long(zone_offset);
    cpu.flags_sub(zone_entry, ZONE_TABLE_INDEX_BASE);
    let zone = ROUTINE_11C_ZONE_TABLE + zone_offset;
    cpu.a[1].set_long(zone);
    routine_11c_object::ZONE.write(object, zone);
    let x = level_object::X.read(object);
    cpu.d[1].set_long(u32::from(x));
    let x_min = routine_11c_zone::X_MIN.read(zone);
    cpu.charge(56 + 28 + 84 + 112 + 84 + 56);
    if (x as i16) < x_min as i16 {
        return_inside(cpu, 0);
        cpu.charge(70 + 56 + 112);
        return cpu.rts();
    }
    cpu.flags_cmp(x, x_min);
    cpu.charge(56);

    cpu.sync(0x04AA82)?;

    let x_max = routine_11c_zone::X_MAX.read(zone);
    cpu.charge(84);
    if x as i16 > x_max as i16 {
        return_inside(cpu, 0);
        cpu.charge(70 + 56 + 112);
        return cpu.rts();
    }
    let y = level_object::Y.read(object);
    cpu.d[1].set_long(u32::from(y));
    let y_min = routine_11c_zone::Y_MIN.read(zone);
    cpu.charge(56 + 84 + 84);
    if (y as i16) < y_min as i16 {
        return_inside(cpu, 0);
        cpu.charge(70 + 56 + 112);
        return cpu.rts();
    }
    let y_max = routine_11c_zone::Y_MAX.read(zone);
    cpu.charge(56 + 84);
    if y as i16 > y_max as i16 {
        return_inside(cpu, 0);
        cpu.charge(70 + 56 + 112);
        return cpu.rts();
    }
    return_inside(cpu, 1);
    cpu.charge(56 + 56 + 112);
    cpu.rts()
}
