use crate::prelude::*;

pub fn sound_channel_add_volume(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D0A)?;

    let channel = cpu.a[5].long();
    let delta = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    let volume = sound_channel::VOLUME.read(channel);
    let adjusted = volume.wrapping_add(delta);
    sound_channel::VOLUME.write(channel, adjusted);

    cpu.d[0].set_byte(delta);
    cpu.flags_add(volume, delta);

    cpu.charge(70 + 56 + 112 + 112);
    cpu.rts()
}
