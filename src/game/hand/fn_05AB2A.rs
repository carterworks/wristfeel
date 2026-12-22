use crate::prelude::*;

pub fn trademark_text_show(cpu: &Cpu) -> Next {
    cpu.sync(0x05AB2A)?;

    LEVEL_SPAWN_STATE.write(0);
    cpu.flags_move(0u8);
    cpu.a[4].set_long(TRADEMARK_TEXT_DESCRIPTOR);

    cpu.charge(112 + 56 + 70);
    cpu.jump(TEXT_OBJECT_FROM_DESCRIPTOR_AFTER_STRING, 0x05AB34)
}
