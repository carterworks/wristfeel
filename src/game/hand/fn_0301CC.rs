use crate::prelude::*;

const MARK: u8 = 3;

pub fn object_table_entry_mark_3(cpu: &Cpu) -> Next {
    cpu.sync(0x0301CC)?;

    let index = u32::from(level_object::SUBSTATE.read(cpu.a[0].long()));
    cpu.d[0].set_long(index);
    write_byte(cpu.a[1].long().wrapping_add(index), MARK);
    cpu.flags_move(MARK);

    cpu.charge(70 + 28 + 84 + 126 + 112);
    cpu.rts()
}
