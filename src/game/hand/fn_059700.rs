use crate::prelude::*;

pub fn story_text_show_plea_for_help(cpu: &Cpu) -> Next {
    cpu.sync(0x059700)?;

    LEVEL_SPAWN_STATE.write(0);
    cpu.flags_move(0u8);
    cpu.a[4].set_long(STORY_PLEA_FOR_HELP_TEXT_DESCRIPTOR);

    cpu.charge(112 + 56 + 70);
    cpu.jump(TEXT_OBJECT_FROM_DESCRIPTOR_AFTER_STRING, 0x05970A)
}
