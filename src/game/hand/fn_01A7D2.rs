use crate::prelude::*;

const FAST_SPEED: u16 = 0x200;
const SLOW_DECAY: u16 = 8;
const FAST_DECAY: u16 = 0x28;

pub fn object_decay_velocity_x(cpu: &Cpu) -> Next {
    cpu.sync(0x01A7D2)?;

    let field = object_slot::VELOCITY_X.of(cpu.a[0].long());
    let velocity = read_word(field);
    cpu.d[0].set_word(velocity);
    if velocity == 0 {
        cpu.flags_move(0u16);
        cpu.charge(84 + 70 + 112);
        return cpu.rts();
    }

    let moving_left = velocity & 0x8000 != 0;
    let speed = if moving_left {
        velocity.wrapping_neg()
    } else {
        velocity
    };
    let fast = speed > FAST_SPEED;
    let decay = if fast { FAST_DECAY } else { SLOW_DECAY };
    cpu.d[0].set_word(speed);
    cpu.d[1].set_long(u32::from(decay));

    let mut decayed = if moving_left {
        velocity.wrapping_add(decay)
    } else {
        velocity.wrapping_sub(decay)
    };
    if moving_left {
        cpu.flags_add(velocity, decay);
    } else {
        cpu.flags_sub(velocity, decay);
    }

    let overshot = (decayed & 0x8000 != 0) != moving_left;
    if overshot {
        decayed = 0;
        cpu.flags_move(0u16);
    }
    write_word(field, decayed);

    cpu.charge(84 + 56 + 28 + 56 + 84 + 112);
    if moving_left {
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    if fast {
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    if moving_left {
        cpu.charge(70);
    } else {
        cpu.charge(56);
    }
    if !overshot {
        cpu.charge(70 + 112);
    } else if moving_left {
        cpu.charge(56 + 112 + 112);
    } else {
        cpu.charge(56 + 70 + 112 + 112);
    }
    cpu.rts()
}
