use crate::prelude::*;

pub fn level_object_place_at_source_offsets(cpu: &Cpu) -> Next {
    cpu.sync(0x05E970)?;

    let object = cpu.a[0].long();
    let source = sign_extended(LEVEL_SCENE_OFFSET_SOURCE_OBJECT.read());
    let x = offset_source_object::OFFSET_X.read(source) as i8 as u16;
    write_word(object_slot::POSITION_X.of(object), x);
    // Read only now: the x store above may land on the source's offset bytes.
    let y = offset_source_object::OFFSET_Y.read(source) as i8 as u16;
    write_word(object_slot::POSITION_Y.of(object), y);

    cpu.a[1].set_long(source);
    cpu.d[0].set_word(y);
    cpu.flags_move(y);
    cpu.charge(84 + 84 + 28 + 84 + 84 + 28 + 84 + 112);
    cpu.rts()
}
