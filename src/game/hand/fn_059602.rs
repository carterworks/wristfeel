use crate::prelude::*;

const NEXT_SPAWN_STATE: u8 = 7;

pub fn story_text_reset_flags_show_corrupted_leaders(cpu: &Cpu) -> Next {
    cpu.sync(0x059602)?;

    LEVEL_SPAWN_STATE.write(NEXT_SPAWN_STATE);
    LEVEL_SCENE_DISMISS_FLAG.write(0);
    cpu.flags_move(0u8);

    cpu.charge(112 + 112);
    cpu.jump(STORY_TEXT_SHOW_CORRUPTED_LEADERS, 0x059608)
}
