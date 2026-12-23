use crate::prelude::*;

fn negate_velocity(cpu: &Cpu, field: u32) {
    let velocity = read_word(field);
    let reversed = velocity.wrapping_neg();
    write_word(field, reversed);
    cpu.flags_sub(0, velocity);
}

pub fn patrol_object_bounce_at_bounds(cpu: &Cpu) -> Next {
    cpu.sync(0x02A99E)?;

    let object = cpu.a[0].long();
    let x = read_word(object_slot::POSITION_X.of(object));
    cpu.d[0].set_word(x);
    let velocity_x = object_slot::VELOCITY_X.read(object) as i16;
    cpu.charge(84 + 84);
    if velocity_x > 0 {
        let x_max = patrol_object::X_MAX.read(object);
        cpu.flags_cmp(x, x_max);
        cpu.charge(56 + 84);
        if (x as i16) < x_max as i16 {
            cpu.charge(70);
        } else {
            negate_velocity(cpu, object_slot::VELOCITY_X.of(object));
            cpu.charge(56 + 112 + 70);
        }
    } else {
        let x_min = patrol_object::X_MIN.read(object);
        cpu.flags_cmp(x, x_min);
        cpu.charge(70 + 84);
        if x as i16 > x_min as i16 {
            cpu.charge(70);
        } else {
            negate_velocity(cpu, object_slot::VELOCITY_X.of(object));
            cpu.charge(56 + 112);
        }
    }

    cpu.sync(0x02A9C0)?;

    let y = read_word(object_slot::POSITION_Y.of(object));
    cpu.d[0].set_word(y);
    let velocity_y = object_slot::VELOCITY_Y.read(object) as i16;
    cpu.charge(84 + 84);
    if velocity_y > 0 {
        let y_max = patrol_object::Y_MAX.read(object);
        cpu.flags_cmp(y, y_max);
        cpu.charge(56 + 84);
        if (y as i16) < y_max as i16 {
            cpu.charge(70 + 112);
            return cpu.rts();
        }
        negate_velocity(cpu, object_slot::VELOCITY_Y.of(object));
        cpu.charge(56 + 112);
    } else {
        cpu.charge(70);
    }

    let y_min = patrol_object::Y_MIN.read(object);
    cpu.flags_cmp(y, y_min);
    cpu.charge(84);
    if y as i16 > y_min as i16 {
        cpu.charge(70);
    } else {
        negate_velocity(cpu, object_slot::VELOCITY_Y.of(object));
        cpu.charge(56 + 112);
    }
    cpu.charge(112);
    cpu.rts()
}
