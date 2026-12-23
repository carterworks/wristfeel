use crate::prelude::*;

const FLAGS_BIT4: u8 = 0x10;

pub fn sound_channel_set_flags_bit4(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9CF6)?;

    let channel = cpu.a[5].long();
    let flags = sound_channel::FLAGS.read(channel);
    cpu.z.set(flags & FLAGS_BIT4 == 0);
    sound_channel::FLAGS.write(channel, flags | FLAGS_BIT4);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
