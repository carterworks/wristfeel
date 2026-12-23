use crate::prelude::*;

const FRAME_PHASE_MASK: u16 = 0x0F;
const HIDDEN_BIT: u8 = 0x02;

pub fn object_blink_every_16_frames(cpu: &Cpu) -> Next {
    cpu.sync(0x042E4E)?;

    let phase = FRAME_COUNTER.read() & FRAME_PHASE_MASK;
    cpu.d[0].set_word(phase);
    cpu.flags_move(phase);
    if phase != 0 {
        cpu.charge(84 + 56 + 70 + 112);
    } else {
        let object = cpu.a[0].long();
        let flags = object_slot::FLAGS.read(object);
        object_slot::FLAGS.write(object, flags ^ HIDDEN_BIT);
        cpu.z.set(flags & HIDDEN_BIT == 0);
        cpu.charge(84 + 56 + 56 + 140 + 112);
    }
    cpu.rts()
}
