use crate::prelude::*;

const MIRROR_FLAG: u8 = 0x80;
const OTHER_FLAGS: u8 = 0x7F;

pub fn object_slot_copy_mirror_flag(cpu: &Cpu) -> Next {
    cpu.sync(0x026048)?;

    let source_mirror = object_slot::FLAGS.read(cpu.a[5].long()) & MIRROR_FLAG;
    let kept_flags = object_slot::FLAGS.read(cpu.a[0].long()) & OTHER_FLAGS;
    let flags = kept_flags | source_mirror;
    object_slot::FLAGS.write(cpu.a[0].long(), flags);

    cpu.d[0].set_byte(source_mirror);
    cpu.d[1].set_byte(flags);
    cpu.flags_move(flags);

    cpu.charge(84 + 56 + 84 + 56 + 28 + 84 + 112);
    cpu.rts()
}
