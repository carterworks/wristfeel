use crate::prelude::*;

const DESCRIPTOR_SIZE: u32 = 0x14;

pub fn text_object_from_descriptor_after_string(cpu: &Cpu) -> Next {
    cpu.sync(0x05B314)?;
    cpu.a[2].set_long(cpu.a[4].long().wrapping_add(DESCRIPTOR_SIZE));
    cpu.charge(56);
    cpu.jump(TEXT_OBJECT_FROM_DESCRIPTOR, 0x05B314)
}
