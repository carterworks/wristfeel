use crate::prelude::*;

const TURNED_FLAG_BIT: u8 = 0x80;

fn negate_velocity(cpu: &Cpu, address: u32) {
    let velocity = read_word(address);
    let negated = velocity.wrapping_neg();
    write_word(address, negated);
    cpu.flags_sub(0, velocity);
}

pub fn routine_4e4_bounce_in_box(cpu: &Cpu) -> Next {
    cpu.sync(0x034FAA)?;

    let object = cpu.a[0].long();
    let x = read_word(object_slot::POSITION_X.of(object));
    cpu.d[0].set_word(x);
    cpu.charge(84 + 84 + 84);
    let armed = routine_4e4_object::X_TURN_ARMED.read(object) != 0;
    let x_limit = if armed {
        routine_4e4_object::X_TURN_ABOVE.read(object)
    } else {
        routine_4e4_object::X_REARM_BELOW.read(object)
    };
    cpu.flags_cmp(x, x_limit);
    let arm;
    if armed {
        arm = (x as i16) <= x_limit as i16;
        cpu.charge(56);
        if arm {
            cpu.charge(56);
        } else {
            cpu.charge(70);
        }
    } else {
        arm = (x as i16) < x_limit as i16;
        cpu.charge(70);
        if arm {
            cpu.charge(70);
        } else {
            cpu.charge(56);
        }
    }

    if arm {
        object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) | TURNED_FLAG_BIT);
        routine_4e4_object::X_TURN_ARMED.write(object, 1);
        cpu.flags_move(1u8);
        cpu.charge(140 + 112 + 70);
    } else {
        let velocity_x = object_slot::VELOCITY_X.read(object);
        object_slot::VELOCITY_X.write(object, velocity_x.wrapping_neg());
        cpu.x.set(velocity_x != 0);
        object_slot::FLAGS.write(
            object,
            object_slot::FLAGS.read(object) & (0xFF ^ TURNED_FLAG_BIT),
        );
        routine_4e4_object::X_TURN_ARMED.write(object, 0);
        cpu.flags_move(0u8);
        cpu.charge(112 + 140 + 112);
    }

    cpu.sync(0x034FE0)?;
    let y = read_word(object_slot::POSITION_Y.of(object));
    cpu.d[0].set_word(y);
    cpu.charge(84 + 84);
    let rising = (object_slot::VELOCITY_Y.read(object) as i16) < 0;
    let y_limit = if rising {
        routine_4e4_object::Y_TURN_BELOW.read(object)
    } else {
        routine_4e4_object::Y_TURN_ABOVE.read(object)
    };
    cpu.flags_cmp(y, y_limit);
    let turn;
    if rising {
        turn = (y as i16) <= y_limit as i16;
        cpu.charge(70 + 84);
        if turn {
            cpu.charge(56);
        } else {
            cpu.charge(70);
        }
    } else {
        turn = y as i16 > y_limit as i16;
        cpu.charge(56 + 84);
        if turn {
            cpu.charge(70);
        } else {
            cpu.charge(56 + 70);
        }
    }
    if turn {
        negate_velocity(cpu, object_slot::VELOCITY_Y.of(object));
        cpu.charge(112);
    }
    cpu.charge(112);
    cpu.rts()
}
