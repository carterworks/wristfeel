use crate::prelude::*;

const FLAG_HIGH_BIT: u8 = 0x80;

pub fn sound_channel_set_flags_bit7(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D4A)?;

    let flags = sound_channel::MODULATION_CONTROL.read(cpu.a[5].long());
    cpu.z.set(flags & FLAG_HIGH_BIT == 0);
    sound_channel::MODULATION_CONTROL.write(cpu.a[5].long(), flags | FLAG_HIGH_BIT);

    cpu.charge(70 + 140 + 112);
    cpu.rts()
}
