use crate::prelude::*;

const NEXT_SPAWN_STATE: u8 = 7;

pub fn story_text_show_hero_captured(cpu: &Cpu) -> Next {
    cpu.sync(0x0596A0)?;

    LEVEL_SPAWN_STATE.write(NEXT_SPAWN_STATE);
    LEVEL_SCENE_DISMISS_FLAG.write(0);
    cpu.flags_move(0u8);
    cpu.a[4].set_long(STORY_HERO_CAPTURED_TEXT_DESCRIPTOR);

    cpu.charge(112 + 112 + 56 + 70);
    cpu.jump(TEXT_OBJECT_FROM_DESCRIPTOR_AFTER_STRING, 0x0596B0)
}
