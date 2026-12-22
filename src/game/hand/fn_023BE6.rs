use crate::prelude::*;

const TRIGGER_CAMERA_X: u16 = 0x1000;
const STATE_TRIGGERED: u8 = 0x04;

pub fn gameplay_d_object_wait_camera_x_1000(cpu: &Cpu) -> Next {
    cpu.sync(0x023BE6)?;

    cpu.a[1].set_long(short_address(CAMERA_X.address));
    let view_left = read_word(CAMERA_X.address);

    if (view_left as i16) < TRIGGER_CAMERA_X as i16 {
        cpu.flags_cmp(view_left, TRIGGER_CAMERA_X);
        cpu.charge(70 + 56 + 84 + 70 + 112);
    } else {
        write_byte(object_slot::STATE.of(cpu.a[0].long()), STATE_TRIGGERED);
        cpu.flags_move(STATE_TRIGGERED);
        cpu.charge(70 + 56 + 84 + 56 + 112 + 112);
    }
    cpu.rts()
}
