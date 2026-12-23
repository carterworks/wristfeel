use crate::prelude::*;

pub fn level_scene_install_vdp_dma_callback(cpu: &Cpu) -> Next {
    cpu.sync(0x054A3E)?;
    VINT_FRAME_CALLBACK.write(VINT_VDP_DMA);
    cpu.flags_move(VINT_VDP_DMA);
    cpu.charge(168);
    cpu.jump(LEVEL_SCENE_ENTER_MODE_8, 0x054A3E)
}
