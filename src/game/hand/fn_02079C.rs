use crate::prelude::*;

const TOWARD_X_MIN: u16 = 2;
const TOWARD_X_MAX: u8 = 4;
const RESULT_TOWARD_X_MIN: u8 = 0x38;
const RESULT_TOWARD_X_MAX: u8 = 0x18;

fn finish(cpu: &Cpu, object: u32, direction: u8, result: u8) {
    patrol_object::DIRECTION.write(object, u16::from(direction));
    cpu.d[0].set_long(u32::from(result));
    cpu.flags_move(u32::from(result));
    cpu.charge(112 + 28);
}

pub fn patrol_turn_at_x_bounds_slot_3(cpu: &Cpu) -> Next {
    cpu.sync(0x02079C)?;

    let object = cpu.a[0].long();
    let x = level_object::X.read(object) as i16;
    cpu.d[0].set_word(x as u16);
    let direction = patrol_object::DIRECTION.read(object);
    cpu.flags_cmp(direction, TOWARD_X_MIN);
    cpu.charge(70 + 84 + 112);
    if direction == TOWARD_X_MIN {
        cpu.charge(56);
    } else {
        let x_max = patrol_object::X_MAX.read(object) as i16;
        cpu.flags_cmp(x as u16, x_max as u16);
        cpu.charge(70 + 84);
        if x <= x_max {
            cpu.charge(56);
            finish(cpu, object, TOWARD_X_MAX, RESULT_TOWARD_X_MAX);
            cpu.charge(112);
            return cpu.rts();
        }
        cpu.charge(70);
    }

    loop {
        cpu.sync(0x02083E)?;
        let x_min = patrol_object::X_MIN.read(object) as i16;
        cpu.flags_cmp(x as u16, x_min as u16);
        cpu.charge(84);
        if x >= x_min {
            cpu.charge(56);
            finish(cpu, object, TOWARD_X_MIN as u8, RESULT_TOWARD_X_MIN);
            cpu.charge(70);
            break;
        }
        let x_max = patrol_object::X_MAX.read(object) as i16;
        cpu.flags_cmp(x as u16, x_max as u16);
        cpu.charge(70 + 84);
        if x <= x_max {
            cpu.charge(56);
            finish(cpu, object, TOWARD_X_MAX, RESULT_TOWARD_X_MAX);
            break;
        }
        cpu.charge(70);
    }
    cpu.charge(112);
    cpu.rts()
}
