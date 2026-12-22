use crate::prelude::*;

pub fn scene_level_script_dispatch(cpu: &Cpu) -> Next {
    cpu.sync(0x00A136)?;

    let scene = u16::from(SCENE_ID.read());
    let entry_offset = u32::from(scene + scene);
    cpu.d[0].set_long(entry_offset);
    cpu.flags_add(scene, scene);

    let handler_offset = sign_extended(read_word(SCENE_LEVEL_SCRIPT_OFFSET_TABLE + entry_offset));
    let handler = SCENE_LEVEL_SCRIPT_OFFSET_TABLE.wrapping_add(handler_offset);
    cpu.a[1].set_long(handler);

    cpu.charge(28 + 84 + 28 + 84 + 126 + 56);
    cpu.jump(handler, 0x00A148)
}
