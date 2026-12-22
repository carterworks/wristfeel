use crate::prelude::*;

const ANGLE_STEP_SHIFT: u8 = 3;
const MIRROR_BIT: u8 = 0x80;

pub fn object_frame_and_mirror_from_angle(cpu: &Cpu) -> Next {
    cpu.sync(0x02B7A6)?;

    let object = cpu.a[0].long();
    let angle = read_byte(object_slot::STATE_SCRATCH_B.of(object));
    let entry_index = u32::from(angle >> ANGLE_STEP_SHIFT);
    cpu.d[0].set_long(entry_index);
    let entry = read_byte(ANGLE_FRAME_AND_MIRROR_TABLE + entry_index);
    let frame = entry & !MIRROR_BIT;
    cpu.d[1].set_byte(frame);

    let flags = object_slot::FLAGS.read(object) & !MIRROR_BIT;
    object_slot::FLAGS.write(object, flags);
    cpu.charge(28 + 84 + 84 + 98 + 140 + 84 + 84 + 112);
    if entry & MIRROR_BIT != 0 {
        object_slot::FLAGS.write(object, flags | MIRROR_BIT);
        cpu.charge(56 + 140);
    } else {
        cpu.charge(70);
    }

    object_slot::FRAME.write(object, frame);
    cpu.flags_move(frame);
    // X is the last bit lsr.w #3 shifted out: bit 2 of the angle byte.
    cpu.x.set(angle >> 2 & 1 != 0);
    cpu.rts()
}
