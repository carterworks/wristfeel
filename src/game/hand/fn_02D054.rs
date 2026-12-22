use crate::prelude::*;

const LAST_UNMIRRORED_FRAME: u8 = 6;
const MIRRORED_FRAME_OFFSET: u8 = 7;
const MIRROR_BIT: u8 = 0x80;

pub fn object_frame_fold_mirrored(cpu: &Cpu) -> Next {
    cpu.sync(0x02D054)?;

    let object = cpu.a[0].long();
    let frame = object_slot::FRAME.read(object);
    let flags = object_slot::FLAGS.read(object);
    if (frame as i8) <= LAST_UNMIRRORED_FRAME as i8 {
        cpu.d[0].set_byte(frame);
        object_slot::FLAGS.write(object, flags & (0xFF ^ MIRROR_BIT));
        cpu.flags_cmp(frame, LAST_UNMIRRORED_FRAME);
        cpu.charge(84 + 56 + 56 + 140 + 112);
    } else {
        let folded = frame.wrapping_sub(MIRRORED_FRAME_OFFSET);
        cpu.d[0].set_byte(folded);
        object_slot::FRAME.write(object, folded);
        object_slot::FLAGS.write(object, flags | MIRROR_BIT);
        // X survives from the subq.b, which never borrows for a frame above 6.
        cpu.x.set(false);
        cpu.flags_move(folded);
        cpu.charge(84 + 56 + 70 + 28 + 84 + 140 + 112);
    }
    // Z is the bit test of the bclr or bset, made before the bit changes.
    cpu.z.set(flags & MIRROR_BIT == 0);
    cpu.rts()
}
