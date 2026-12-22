use crate::prelude::*;

const MIRROR_BIT: u8 = 0x80;
const BIT_6: u8 = 0x40;

pub fn object_flags_clear_bits_7_6(cpu: &Cpu) -> Next {
    cpu.sync(0x03A4FA)?;

    let object = cpu.a[0].long();
    let flags = object_slot::FLAGS.read(object);
    let unmirrored = flags ^ flags & MIRROR_BIT;
    object_slot::FLAGS.write(object, unmirrored ^ unmirrored & BIT_6);
    // Z is the test of bit 6 made by the second bit instruction, before it changes the bit.
    cpu.z.set(flags & BIT_6 == 0);

    cpu.charge(70 + 140 + 140 + 112);
    cpu.rts()
}
