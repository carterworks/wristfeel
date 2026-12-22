use crate::prelude::*;

pub fn object_save_position(cpu: &Cpu) -> Next {
    cpu.sync(0x02B758)?;

    let object = cpu.a[0].long();
    let x = read_word(object_slot::POSITION_X.of(object));
    object_slot::VELOCITY_X.write(object, x);
    let y = read_word(object_slot::POSITION_Y.of(object));
    object_slot::VELOCITY_Y.write(object, y);

    cpu.d[0].set_word(y);
    cpu.flags_move(y);
    cpu.charge(4 * 84 + 112);
    cpu.rts()
}
