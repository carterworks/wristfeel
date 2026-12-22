use crate::prelude::*;

const AREA_RIGHT: u16 = 0x180;
const AREA_LEFT: u16 = 0x80;
const AREA_BOTTOM: u16 = 0x80;
const AREA_TOP: u16 = 0x20;
const CLAMPED: u32 = 1;
const INSIDE: u32 = 0;

fn compare_limit(cpu: &Cpu, limit: u16, coordinate: u16) {
    cpu.d[0].set_word(limit);
    cpu.flags_cmp(limit, coordinate);
}

fn stop(cpu: &Cpu, object: u32) {
    object_slot::VELOCITY_X.write(object, 0);
    object_slot::VELOCITY_Y.write(object, 0);
    cpu.d[0].set_long(CLAMPED);
    cpu.flags_move(CLAMPED);
}

pub fn routine_570_clamp_to_play_area(cpu: &Cpu) -> Next {
    cpu.sync(0x03F36E)?;
    let object = cpu.a[0].long();
    let x = read_word(OBJECT_03F0_X_FIXED.address);
    cpu.d[1].set_word(x);
    compare_limit(cpu, AREA_RIGHT, x);
    cpu.charge(84 + 56 + 28);
    let mut clamped_x = AREA_RIGHT;
    let mut out_of_area = (AREA_RIGHT as i16) < x as i16;
    if out_of_area {
        cpu.charge(70);
    } else {
        compare_limit(cpu, AREA_LEFT, x);
        cpu.charge(56 + 56 + 28);
        clamped_x = AREA_LEFT;
        out_of_area = AREA_LEFT as i16 > x as i16;
        if out_of_area {
            cpu.charge(70);
        } else {
            cpu.charge(56);
        }
    }
    if out_of_area {
        write_word(OBJECT_03F0_X_FIXED.address, clamped_x);
        level_object::X.write(object, clamped_x);
        stop(cpu, object);
        cpu.charge(84 + 84 + 168 + 28 + 112);
        return cpu.rts();
    }
    cpu.sync(0x03F382)?;

    let object = cpu.a[0].long();
    let y = read_word(OBJECT_03F0_Y_FIXED.address);
    cpu.d[1].set_word(y);
    compare_limit(cpu, AREA_BOTTOM, y);
    cpu.charge(84 + 56 + 28);
    let mut clamped_y = AREA_BOTTOM;
    let mut out_of_area = (AREA_BOTTOM as i16) < y as i16;
    if out_of_area {
        cpu.charge(70);
    } else {
        compare_limit(cpu, AREA_TOP, y);
        cpu.charge(56 + 56 + 28);
        clamped_y = AREA_TOP;
        out_of_area = AREA_TOP as i16 > y as i16;
        if out_of_area {
            cpu.charge(70);
        } else {
            cpu.charge(56);
        }
    }
    if out_of_area {
        write_word(OBJECT_03F0_Y_FIXED.address, clamped_y);
        level_object::Y.write(object, clamped_y);
        stop(cpu, object);
        cpu.charge(84 + 84 + 168 + 28 + 112);
        return cpu.rts();
    }
    cpu.d[0].set_long(INSIDE);
    cpu.flags_move(INSIDE);
    cpu.charge(28 + 112);
    cpu.rts()
}
