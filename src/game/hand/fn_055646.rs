use crate::prelude::*;

pub fn level_scene_handler_dispatch(cpu: &Cpu) -> Next {
    cpu.sync(0x055646)?;

    let scene = u16::from(SCENE_ID.read());
    let entry_offset = u32::from(scene + scene);
    cpu.d[0].set_long(entry_offset);
    cpu.flags_add(scene, scene);

    let handler_offset = sign_extended(read_word(LEVEL_SCENE_HANDLER_OFFSET_TABLE + entry_offset));
    let handler = LEVEL_SCENE_HANDLER_OFFSET_TABLE.wrapping_add(handler_offset);
    cpu.a[1].set_long(handler);

    cpu.charge(28 + 84 + 28 + 84 + 126 + 56);
    cpu.jump(handler, 0x055658)
}
