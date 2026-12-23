use crate::prelude::*;

const DEAD_ZONE: i16 = 2;
const CHASE_SPEED: u16 = 0x400;

pub fn object_set_velocity_x_toward_object_x_fixed(cpu: &Cpu) -> Next {
    cpu.sync(0x03C578)?;

    let object = cpu.a[0].long();
    let target_x = read_word(OBJECT_X_FIXED.address);
    let own_x = level_object::X.read(object);
    let offset = target_x.wrapping_sub(own_x);
    // X holds the borrow of sub.w, then the neg.w that runs after it (always 1, its operand is
    // non-zero).
    cpu.x.set(own_x > target_x);
    cpu.d[0].set_word(offset);
    cpu.charge(28 + 84 + 84 + 28);

    let mut distance = offset;
    if (offset as i16) < 0 {
        distance = offset.wrapping_neg();
        cpu.x.set(true);
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_word(distance);
    cpu.charge(56);

    let mut velocity: u16 = 0;
    if (distance as i16) <= DEAD_ZONE {
        cpu.charge(70);
    } else {
        velocity = CHASE_SPEED;
        cpu.charge(56 + 56 + 28);
        if (offset as i16) < 0 {
            velocity = CHASE_SPEED.wrapping_neg();
            cpu.x.set(true);
            cpu.charge(56 + 28);
        } else {
            cpu.charge(70);
        }
    }
    cpu.d[2].set_long(u32::from(velocity));
    object_slot::VELOCITY_X.write(object, velocity);
    cpu.flags_move(velocity);
    cpu.charge(84 + 112);
    cpu.rts()
}
