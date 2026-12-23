use crate::prelude::*;

pub fn camera_set_y_from_object(cpu: &Cpu) -> Next {
    cpu.sync(0x0525BA)?;

    let y = level_object::Y.read(cpu.a[0].long());
    write_word(CAMERA_Y.address, y);
    cpu.d[2].set_word(y);
    cpu.flags_move(y);

    cpu.charge(84 + 84 + 112);
    cpu.rts()
}
