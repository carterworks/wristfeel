use crate::prelude::*;

pub fn level_scene_frame(cpu: &Cpu) -> Next {
    cpu.sync(0x054A08)?;

    RANDOM_ENABLED.write(1);
    let phase = SCENE_PHASE.read();
    let doubled = phase.wrapping_add(phase);
    let entry_offset = doubled.wrapping_add(doubled);
    cpu.d[0].set_word(entry_offset);
    cpu.flags_add(doubled, doubled);

    let target = sign_extended(entry_offset).wrapping_add(0x054A1A) & 0xFFFFFF;
    cpu.charge(112 + 84 + 28 + 28 + 98);
    cpu.jump(target, 0x054A16)
}
