use crate::prelude::*;

pub fn level_scene_upload_script_run(cpu: &Cpu) -> Next {
    cpu.sync(0x05540A)?;

    let scene = u16::from(SCENE_ID.read());
    let offset_index = u32::from(scene * 4);
    let script = read_long(LEVEL_SCENE_UPLOAD_SCRIPT_TABLE + offset_index);
    cpu.d[0].set_long(offset_index);
    cpu.d[1].set_long(script);
    // X stays from the second add.w that scaled the scene; the move.l sets the rest.
    cpu.flags_add(scene * 2, scene * 2);
    cpu.flags_move(script);

    if script & 0x8000_0000 != 0 {
        cpu.charge(28 + 84 + 28 + 28 + 126 + 70 + 112);
        return cpu.rts();
    }
    cpu.a[1].set_long(script);
    cpu.charge(28 + 84 + 28 + 28 + 126 + 56 + 28 + 84);
    cpu.jump(VDP_SCRIPT_RUN, 0x05541C)
}
