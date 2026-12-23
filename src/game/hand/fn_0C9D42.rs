use crate::prelude::*;

pub fn sound_channel_load_note_multiplier(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D42)?;

    let channel = cpu.a[5].long();
    let value = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    sound_channel::NOTE_MULTIPLIER.write(channel, value);
    cpu.flags_move(value);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
