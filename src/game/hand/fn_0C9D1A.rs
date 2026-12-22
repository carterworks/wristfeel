use crate::prelude::*;

const VIBRATO_ENABLE: u8 = 0x80;

fn next_sequence_byte(cpu: &Cpu) -> u8 {
    let value = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    value
}

pub fn sound_channel_set_vibrato(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D1A)?;

    let channel = cpu.a[5].long();
    sound_channel::MODULATION_CONTROL.write(
        channel,
        sound_channel::MODULATION_CONTROL.read(channel) | VIBRATO_ENABLE,
    );
    sound_channel::VIBRATO_POINTER.write(channel, cpu.a[4].long());
    sound_channel::VIBRATO_DELAY.write(channel, next_sequence_byte(cpu));
    sound_channel::VIBRATO_SPEED.write(channel, next_sequence_byte(cpu));
    sound_channel::VIBRATO_DELTA.write(channel, next_sequence_byte(cpu));
    let step_byte = next_sequence_byte(cpu);
    let step = step_byte >> 1;
    cpu.d[0].set_byte(step);
    // X keeps the bit the lsr.b shifted out.
    cpu.x.set(step_byte & 1 != 0);
    sound_channel::VIBRATO_STEP.write(channel, step);
    sound_channel::VIBRATO_ACCUMULATOR.write(channel, 0);
    cpu.flags_move(0u16);

    cpu.charge(70 + 140 + 112 + 112 + 112 + 112 + 56 + 42 + 14 + 84 + 112 + 112);
    cpu.rts()
}
