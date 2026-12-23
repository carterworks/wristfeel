use crate::prelude::*;

const SCENE_MARKER: u8 = 0x80;

pub fn vdp_script_run_scene(cpu: &Cpu) -> Next {
    cpu.sync(0x04266A)?;

    let scene = u16::from(SCENE_ID.read());
    VDP_SCRIPT_SCENE_ID_COPY.write(scene as u8);
    VDP_SCRIPT_SCENE_MARKER.write(SCENE_MARKER);

    let offset_index = u32::from(scene * 2);
    cpu.d[0].set_long(offset_index);
    cpu.flags_add(scene, scene);
    let script_offset = read_word(SCENE_UPLOAD_SCRIPT_TABLE + offset_index) as i16;
    cpu.a[1].set_long(SCENE_UPLOAD_SCRIPT_TABLE.wrapping_add(script_offset as u32));

    cpu.charge(140 + 112 + 28 + 84 + 28 + 56 + 126 + 84);
    cpu.jump(VDP_SCRIPT_RUN, 0x042686)
}
