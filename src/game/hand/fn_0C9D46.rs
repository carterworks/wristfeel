use crate::prelude::*;

pub fn sound_channel_add_transpose(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D46)?;

    let channel = cpu.a[5].long();
    let delta = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    let transpose = sound_channel::TRANSPOSE.read(channel);
    let adjusted = transpose.wrapping_add(delta);
    sound_channel::TRANSPOSE.write(channel, adjusted);

    cpu.d[0].set_byte(delta);
    cpu.flags_add(transpose, delta);

    cpu.charge(70 + 56 + 112 + 112);
    cpu.rts()
}
