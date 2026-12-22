use crate::prelude::*;

pub fn level_object_set_y_and_clear_substate(cpu: &Cpu) -> Next {
    cpu.sync(0x01A3AA)?;

    let object = cpu.a[0].long();
    level_object::Y.write(object, read_word(GAMEPLAY_SHARED_VALUE.address));
    level_object::SUBSTATE.write(object, 0);
    cpu.flags_move(0u8);

    cpu.charge(140 + 112 + 112);
    cpu.rts()
}
