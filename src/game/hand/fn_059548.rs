use crate::prelude::*;

const DISMISS_SET: u8 = 0xFF;

pub fn story_text_show_evil_alien_force(cpu: &Cpu) -> Next {
    cpu.sync(0x059548)?;

    LEVEL_SCENE_DISMISS_FLAG.write(DISMISS_SET);
    LEVEL_SPAWN_STATE.write(0);
    cpu.flags_move(0u8);
    cpu.a[4].set_long(STORY_EVIL_ALIEN_FORCE_TEXT_DESCRIPTOR);

    cpu.charge(112 + 112 + 56 + 70);
    cpu.jump(TEXT_OBJECT_FROM_DESCRIPTOR_AFTER_STRING, 0x059558)
}
