use crate::prelude::*;

pub fn story_text_show_far_off_galaxy(cpu: &Cpu) -> Next {
    cpu.sync(0x059514)?;

    cpu.a[4].set_long(STORY_FAR_OFF_GALAXY_TEXT_DESCRIPTOR);

    cpu.charge(56 + 70);
    cpu.jump(TEXT_OBJECT_FROM_DESCRIPTOR_AFTER_STRING, 0x059518)
}
