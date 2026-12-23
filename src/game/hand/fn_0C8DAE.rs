use crate::prelude::*;

const KEY_OFF_PENDING_BIT: u8 = 0x02;

pub fn sound_pan_step(cpu: &Cpu) -> Next {
    cpu.sync(0x0C8DAE)?;

    let channel = cpu.a[5].long();
    let flags = sound_channel::FLAGS.read(channel);
    if flags & KEY_OFF_PENDING_BIT != 0 {
        // btst sets only Z; N, V, C and X stay as the caller left them.
        cpu.z.set(false);
        cpu.charge(84 + 70);
        return cpu.jump(SOUND_PAN_STEP_NO_OP, 0x0C8DB2);
    }

    let pan_type = sound_channel::PAN_ENVELOPE_TYPE.read(channel);
    let entry_offset = u16::from(pan_type) << 1;
    cpu.d[0].set_long(u32::from(entry_offset));
    cpu.flags_move(entry_offset);
    // lsl.w of a byte value shifts out a zero bit into X.
    cpu.x.set(false);

    let target = SOUND_PAN_STEP_NO_OP + u32::from(entry_offset);
    cpu.charge(84 + 56 + 28 + 84 + 42 + 14 + 98);
    cpu.jump(target, 0x0C8DBC)
}
