use crate::prelude::*;

pub fn level_scene_phase_2_if_flag_4(cpu: &Cpu) -> Next {
    cpu.sync(0x05C5C0)?;

    let layout_flag = object_pair_position_layout::FLAG.read(OBJECT_PAIR_POSITION.address);
    if layout_flag == 0 {
        cpu.flags_move(layout_flag);
        cpu.charge(84 + 70 + 112);
    } else {
        SCENE_PHASE.write(2);
        cpu.flags_move(2u16);
        cpu.charge(84 + 56 + 112 + 112);
    }
    cpu.rts()
}
