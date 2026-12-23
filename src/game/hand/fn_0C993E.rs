use crate::prelude::*;

const HOLD_BIT: u8 = 0x10;
const SUPPRESSED_BIT: u8 = 0x04;

pub fn sound_key_off(cpu: &Cpu) -> Next {
    cpu.sync(0x0C993E)?;

    let flags = sound_channel::FLAGS.read(cpu.a[5].long());
    // btst leaves N, V and C alone and sets Z from the tested bit.
    cpu.z.set(flags & HOLD_BIT == 0);
    if flags & HOLD_BIT != 0 {
        cpu.charge(84 + 70 + 112);
        return cpu.rts();
    }
    cpu.z.set(flags & SUPPRESSED_BIT == 0);
    if flags & SUPPRESSED_BIT != 0 {
        cpu.charge(84 + 56 + 84 + 70 + 112);
        return cpu.rts();
    }
    cpu.charge(84 + 56 + 84 + 56);
    cpu.jump(SOUND_KEY_OFF_CHANNEL, 0x0C9948)
}
