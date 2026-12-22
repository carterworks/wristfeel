use crate::prelude::*;

const MIRROR_BIT: u8 = 0x80;
const UNMIRRORED_MASK: u8 = 0x7F;
const MIRROR_LIMIT_X: u16 = 0x120;

pub fn object_mirror_left_of_screen_x_120(cpu: &Cpu) -> Next {
    cpu.sync(0x02EE3C)?;

    let object = cpu.a[0].long();
    let flags = object_slot::FLAGS.read(object) & UNMIRRORED_MASK;
    object_slot::FLAGS.write(object, flags);
    let screen_x = object_slot::SCREEN_X.read(object);
    cpu.flags_cmp(screen_x, MIRROR_LIMIT_X);
    if screen_x as i16 >= MIRROR_LIMIT_X as i16 {
        cpu.charge(140 + 112 + 70 + 112);
    } else {
        object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) | MIRROR_BIT);
        // The bset tests the bit the bclr above just cleared.
        cpu.z.set(true);
        cpu.charge(140 + 112 + 56 + 140 + 112);
    }
    cpu.rts()
}
