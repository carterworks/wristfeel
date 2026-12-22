use crate::prelude::*;

const FREE_ON_RETURN_BIT: u8 = 0x01;

pub fn object_free_on_return_if_flag0(cpu: &Cpu) -> Next {
    cpu.sync(0x03F024)?;

    let flags = object_slot::FLAGS.read(cpu.a[0].long());
    if flags & FREE_ON_RETURN_BIT == 0 {
        cpu.z.set(true);
        cpu.charge(112 + 70 + 112);
    } else {
        // Replacing the return address makes the rts below free the object.
        write_long(cpu.a[7].long(), OBJECT_FREE_JUMP);
        cpu.flags_move(OBJECT_FREE_JUMP);
        cpu.charge(112 + 56 + 140 + 112);
    }
    cpu.rts()
}
