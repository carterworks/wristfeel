use crate::prelude::*;

const DRIFT_X_BIT: u8 = 0x08;
const DRIFT_Y_BIT: u8 = 0x80;
const DRIFT_SPEED_X: u16 = 0x40;
const DRIFT_SPEED_Y: u16 = 0x30;

fn charge_drift(cpu: &Cpu, bit_set: bool) {
    cpu.charge(112);
    if bit_set {
        cpu.charge(56 + 112 + 70);
    } else {
        cpu.charge(70 + 112);
    }
}

pub fn drift_velocity_from_frame_counter(cpu: &Cpu) -> Next {
    cpu.sync(0x0462B8)?;

    let moving_right = read_byte(FRAME_COUNTER.address) & DRIFT_X_BIT != 0;
    object_slot::VELOCITY_X.write(
        cpu.a[0].long(),
        if moving_right {
            DRIFT_SPEED_X
        } else {
            DRIFT_SPEED_X.wrapping_neg()
        },
    );

    let moving_down = frame_counter_layout::LOW_BYTE.read(FRAME_COUNTER.address) & DRIFT_Y_BIT != 0;
    let velocity_y = if moving_down {
        DRIFT_SPEED_Y
    } else {
        DRIFT_SPEED_Y.wrapping_neg()
    };
    object_slot::VELOCITY_Y.write(cpu.a[0].long(), velocity_y);
    cpu.flags_move(velocity_y);

    cpu.charge(70 + 112);
    charge_drift(cpu, moving_right);
    charge_drift(cpu, moving_down);
    cpu.rts()
}
