use crate::prelude::*;

pub fn sound_channel_load_pal_duration(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D84)?;

    let pal = IS_PAL.read();
    cpu.flags_move(pal);

    if pal == 0 {
        cpu.a[4].advance(1);
        cpu.charge(70 + 112 + 84 + 112 + 112);
        return cpu.rts();
    }

    let channel = cpu.a[5].long();
    sound_channel::DURATION.write(channel, read_byte(cpu.a[4].long()));
    let duration = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    sound_channel::DURATION_RELOAD.write(channel, duration);
    cpu.flags_move(duration);

    cpu.charge(70 + 112 + 70 + 112 + 112 + 112);
    cpu.rts()
}
