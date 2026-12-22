use crate::prelude::*;

pub fn routine_114_place_at_home_plus_offset(cpu: &Cpu) -> Next {
    cpu.sync(0x04D8D0)?;

    let object = cpu.a[0].long();
    write_word(
        object_slot::POSITION_X.of(object),
        routine_114_object::HOME_X.read(object),
    );
    write_word(
        object_slot::POSITION_Y.of(object),
        routine_114_object::HOME_Y.read(object),
    );

    let entry_offset = u32::from(u16::from(routine_114_object::OFFSET_INDEX.read(object)) * 2);
    cpu.d[0].set_long(entry_offset);
    let offset_x = read_word(ROUTINE_114_OFFSET_X_TABLE + entry_offset);
    let offset_y = read_word(ROUTINE_114_OFFSET_Y_TABLE + entry_offset);
    cpu.d[1].set_word(offset_x);
    cpu.d[2].set_word(offset_y);

    let home_x = read_word(object_slot::POSITION_X.of(object));
    write_word(
        object_slot::POSITION_X.of(object),
        home_x.wrapping_add(offset_x),
    );
    let home_y = read_word(object_slot::POSITION_Y.of(object));
    let y = home_y.wrapping_add(offset_y);
    write_word(object_slot::POSITION_Y.of(object), y);
    cpu.flags_add(home_y, offset_y);

    cpu.charge(140 + 140 + 28 + 84 + 28 + 98 + 98 + 112 + 112 + 112);
    cpu.rts()
}
