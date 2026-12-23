use crate::prelude::*;

const MIRROR_BIT: u8 = 0x80;
const BIT_6: u8 = 0x40;

pub fn object_flags_clear_bit7_set_bit6(cpu: &Cpu) -> Next {
    cpu.sync(0x03A4FE)?;

    let object = cpu.a[0].long();
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags & !MIRROR_BIT | BIT_6);
    // Z is the test of bit 6 made by the second bit instruction, before it changes the bit.
    cpu.z.set(flags & BIT_6 == 0);

    cpu.charge(70 + 140 + 140 + 112);
    cpu.rts()
}
