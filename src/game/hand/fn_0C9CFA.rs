use crate::prelude::*;

pub fn sound_channel_load_gate(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9CFA)?;

    let channel = cpu.a[5].long();
    sound_channel::GATE.write(channel, read_byte(cpu.a[4].long()));
    // The original reads the stream byte a second time for the reload.
    let gate_reload = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    sound_channel::GATE_RELOAD.write(channel, gate_reload);
    sound_channel::STACCATO.write(channel, 0);
    cpu.flags_move(0u8);

    cpu.charge(70 + 112 + 112 + 112 + 112);
    cpu.rts()
}
