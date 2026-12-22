use crate::prelude::*;

const VIBRATO_ENABLED: u8 = 0x80;

pub fn sound_channel_clear_flags_bit7(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D4E)?;

    let channel = cpu.a[5].long();
    let control = sound_channel::MODULATION_CONTROL.read(channel);
    cpu.z.set(control & VIBRATO_ENABLED == 0);
    sound_channel::MODULATION_CONTROL.write(channel, control ^ control & VIBRATO_ENABLED);

    cpu.charge(70 + 140 + 112);
    cpu.rts()
}
