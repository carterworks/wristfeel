use crate::prelude::*;

pub fn sound_channel_load_note_length(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D78)?;

    let staccato = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    sound_channel::STACCATO.write(cpu.a[5].long(), staccato);
    cpu.flags_move(staccato);

    sound_channel::GATE.write(cpu.a[5].long(), 0);
    sound_channel::GATE_RELOAD.write(cpu.a[5].long(), 0);
    cpu.flags_move(0u8);

    cpu.charge(70 + 112 + 112 + 112 + 112);
    cpu.rts()
}
