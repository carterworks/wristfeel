use crate::prelude::*;

pub fn sound_apply_gate(cpu: &Cpu) -> Next {
    cpu.sync(0x0C8B16)?;

    let channel = cpu.a[5].long();
    let staccato = sound_channel::STACCATO.read(channel);
    cpu.charge(84);

    if staccato != 0 {
        let duration = sound_channel::DURATION_RELOAD.read(channel);
        let shortened = duration.wrapping_sub(staccato);
        cpu.d[0].set_byte(shortened);
        sound_channel::GATE_RELOAD.write(channel, shortened);
        // X keeps the borrow of the shortening: the moves after it leave X alone.
        cpu.x.set(duration < staccato);
        cpu.charge(84 + 84 + 84 + 84);
    } else {
        cpu.charge(70);
    }

    let gate = sound_channel::GATE_RELOAD.read(channel);
    sound_channel::GATE.write(channel, gate);
    cpu.flags_move(gate);

    cpu.charge(140 + 112);
    cpu.rts()
}
