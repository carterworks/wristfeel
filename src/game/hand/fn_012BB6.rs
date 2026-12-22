use crate::prelude::*;

const PRIORITY_LINE: u16 = 0xA8;
const LOW_PRIORITY_FLAG: u8 = 0x10;

pub fn object_slot_set_priority_by_y(cpu: &Cpu) -> Next {
    cpu.sync(0x012BB6)?;

    let object = cpu.a[1].long();
    let y = level_object::Y.read(object);
    cpu.d[2].set_word(y);
    cpu.flags_cmp(y, PRIORITY_LINE);

    let flags = object_slot::FLAGS.read(object);
    cpu.z.set(flags & LOW_PRIORITY_FLAG == 0);
    if y as i16 > PRIORITY_LINE as i16 {
        object_slot::FLAGS.write(object, flags | LOW_PRIORITY_FLAG);
        cpu.charge(84 + 56 + 56 + 140 + 112);
    } else {
        object_slot::FLAGS.write(object, flags & !LOW_PRIORITY_FLAG);
        cpu.charge(84 + 56 + 70 + 140 + 112);
    }
    cpu.rts()
}
