use crate::prelude::*;

pub fn sound_channel_load_instrument_number(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D2E)?;

    let channel = cpu.a[5].long();
    let value = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    sound_channel::INSTRUMENT.write(channel, value);
    cpu.flags_move(value);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
