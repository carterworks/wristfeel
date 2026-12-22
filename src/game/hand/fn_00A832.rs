use crate::prelude::*;

pub fn gameplay_a_apply_camera_limits(cpu: &Cpu) -> Next {
    cpu.sync(0x00A832)?;

    let camera_max_address = cpu.a[1].long();
    let camera_min_address =
        camera_max_address.wrapping_add(CAMERA_MIN_X.address - CAMERA_MAX_X.address);

    OBJECT_LIMIT_X_MAX.write(0x02D0);
    OBJECT_LIMIT_X_MIN.write(0x03F0);
    write_word(camera_min_address, 0x02C0);
    write_word(camera_max_address, 0x02C0);
    PLAYER_ACTION_STATE.write(0x0003);
    cpu.flags_move(0x0003_u16);

    cpu.charge(70 + 6 * 112);
    cpu.rts()
}
