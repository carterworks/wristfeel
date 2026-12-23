use crate::prelude::*;

pub fn camera_x_outside_window(cpu: &Cpu) -> Next {
    cpu.sync(0x02118C)?;

    let row_offset = u32::from(level_object::SUBSTATE.read(cpu.a[0].long())) * X_WINDOW_LAYOUT_SIZE;
    let row = CAMERA_X_WINDOW_TABLE + row_offset;
    let camera = read_word(CAMERA_X.address);
    cpu.d[1].set_word(camera);
    cpu.charge(28 + 84 + 42 + 28 + 84 + 98);
    let outside;
    if (camera as i16) < x_window_layout::MIN.read(row) as i16 {
        cpu.charge(70);
        outside = true;
    } else {
        outside = camera as i16 > x_window_layout::MAX.read(row) as i16;
        cpu.charge(56 + 98);
        if outside {
            cpu.charge(70);
        } else {
            cpu.charge(56);
        }
    }

    cpu.x.set(false);
    cpu.d[0].set_long(u32::from(outside));
    cpu.flags_move(u16::from(outside));

    cpu.charge(56 + 112);
    cpu.rts()
}
