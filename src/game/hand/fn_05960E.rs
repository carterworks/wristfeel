use crate::prelude::*;

pub fn story_text_show_corrupted_leaders(cpu: &Cpu) -> Next {
    cpu.sync(0x05960E)?;

    cpu.a[4].set_long(STORY_CORRUPTED_LEADERS_TEXT_DESCRIPTOR);

    cpu.charge(56 + 70);
    cpu.jump(TEXT_OBJECT_FROM_DESCRIPTOR_AFTER_STRING, 0x059612)
}
