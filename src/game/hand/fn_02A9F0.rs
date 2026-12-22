use crate::prelude::*;

const LIMIT_BELOW_SHARED_Y: u16 = 0x20;
const DOWNWARD_VELOCITY_Y: u16 = 0x100;

pub fn object_keep_below_shared_y_plus_20(cpu: &Cpu) -> Next {
    cpu.sync(0x02A9F0)?;

    let object = cpu.a[0].long();
    let y = read_word(object_slot::POSITION_Y.of(object));
    let shared_y = read_word(GAMEPLAY_SHARED_VALUE.address);
    let limit = shared_y.wrapping_add(LIMIT_BELOW_SHARED_Y);
    cpu.flags_add(shared_y, LIMIT_BELOW_SHARED_Y);
    cpu.d[0].set_word(y);
    cpu.d[1].set_word(limit);

    if y as i16 > limit as i16 {
        cpu.flags_cmp(y, limit);
        cpu.charge(84 + 84 + 56 + 28 + 70 + 112);
        return cpu.rts();
    }

    write_word(object_slot::POSITION_Y.of(object), limit);
    let velocity_y = object_slot::VELOCITY_Y.read(object);
    if velocity_y as i16 >= 0 {
        cpu.flags_move(velocity_y);
        cpu.charge(84 + 84 + 56 + 28 + 56 + 84 + 84 + 70 + 112);
        return cpu.rts();
    }

    object_slot::VELOCITY_Y.write(object, DOWNWARD_VELOCITY_Y);
    cpu.flags_move(DOWNWARD_VELOCITY_Y);
    cpu.charge(84 + 84 + 56 + 28 + 56 + 84 + 84 + 56 + 112 + 112);
    cpu.rts()
}
