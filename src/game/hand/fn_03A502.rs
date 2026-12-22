use crate::prelude::*;

const MIRROR_BIT: u8 = 0x80;
const BIT_6: u8 = 0x40;

pub fn object_flags_set_bits_7_6(cpu: &Cpu) -> Next {
    cpu.sync(0x03A502)?;

    let object = cpu.a[0].long();
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags | MIRROR_BIT);
    let mirrored = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, mirrored | BIT_6);
    cpu.z.set(mirrored & BIT_6 == 0);

    cpu.charge(70 + 140 + 140 + 112);
    cpu.rts()
}
