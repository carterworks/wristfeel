use crate::prelude::*;

const STATE_MOVING_RIGHT: u8 = 2;
const STATE_MOVING_LEFT: u8 = 1;

pub fn object_delay_then_state_by_velocity_x_sign(cpu: &Cpu) -> Next {
    cpu.sync(0x02B71C)?;

    let object = cpu.a[0].long();
    let delay = object_slot::DELAY_FRAMES.read(object);
    let remaining = delay.wrapping_sub(1);
    object_slot::DELAY_FRAMES.write(object, remaining);
    cpu.flags_sub(delay, 1);

    if remaining != 0 {
        cpu.charge(70 + 112 + 70 + 112);
        return cpu.rts();
    }

    write_byte(object_slot::STATE.of(object), STATE_MOVING_RIGHT);
    let velocity_x = object_slot::VELOCITY_X.read(object);
    cpu.flags_move(velocity_x);
    if velocity_x & 0x8000 == 0 {
        cpu.charge(70 + 112 + 84 + 112 + 84 + 70 + 112);
        return cpu.rts();
    }

    write_byte(object_slot::STATE.of(object), STATE_MOVING_LEFT);
    cpu.flags_move(STATE_MOVING_LEFT);
    cpu.charge(70 + 112 + 84 + 112 + 84 + 56 + 112 + 112);
    cpu.rts()
}
