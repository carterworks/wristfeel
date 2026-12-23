use crate::prelude::*;

const MINIMUM_COORDINATE: u16 = 0x10;

fn raise_to_minimum(cpu: &Cpu, coordinate: u16) -> bool {
    cpu.d[0].set_word(coordinate);
    if coordinate as i16 > MINIMUM_COORDINATE as i16 {
        cpu.flags_cmp(coordinate, MINIMUM_COORDINATE);
        return false;
    }
    cpu.flags_move(MINIMUM_COORDINATE);
    true
}

pub fn level_object_clamp_position_to_minimum(cpu: &Cpu) -> Next {
    cpu.sync(0x049F2C)?;

    let object = cpu.a[0].long();
    cpu.charge(84 + 56 + 84 + 56 + 112);
    if raise_to_minimum(cpu, level_object::X.read(object)) {
        level_object::X.write(object, MINIMUM_COORDINATE);
        cpu.charge(56 + 112);
    } else {
        cpu.charge(70);
    }
    if raise_to_minimum(cpu, level_object::Y.read(object)) {
        level_object::Y.write(object, MINIMUM_COORDINATE);
        cpu.charge(56 + 112);
    } else {
        cpu.charge(70);
    }
    cpu.rts()
}
