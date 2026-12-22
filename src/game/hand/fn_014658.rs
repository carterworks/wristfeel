use crate::prelude::*;

pub fn scene_layer_scroll_rows_scene_0(cpu: &Cpu) -> Next {
    cpu.sync(0x014658)?;

    cpu.a[3].set_long(SCENE_0_SCROLL_BANDS);

    cpu.charge(70 + 84 + 70);
    cpu.jump(SCENE_LAYER_SCROLL_ROWS_RUN, 0x014834)
}
