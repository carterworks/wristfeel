use crate::prelude::*;

const PAN_REGISTER: u8 = 0xB4;

fn next_byte(cpu: &Cpu) -> u8 {
    let value = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    value
}

pub fn sound_channel_load_pan_envelope(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9CEA)?;

    let channel = cpu.a[5].long();
    let kind = next_byte(cpu);
    sound_channel::PAN_ENVELOPE_TYPE.write(channel, kind);
    if kind == 0 {
        let pan = sound_channel::PAN_SHADOW.read(channel);
        cpu.d[0].set_byte(PAN_REGISTER);
        cpu.d[1].set_byte(pan);
        cpu.flags_move(pan);
        cpu.charge(70 + 112 + 70 + 56 + 84 + 70);
        return cpu.jump(SOUND_CHANNEL_WRITE_REGISTER, 0x0C9DE0);
    }
    sound_channel::PAN_ENVELOPE_INDEX.write(channel, next_byte(cpu));
    sound_channel::PAN_POSITION.write(channel, next_byte(cpu));
    sound_channel::PAN_END.write(channel, next_byte(cpu));
    let speed = next_byte(cpu);
    sound_channel::PAN_SPEED_RELOAD.write(channel, speed);
    sound_channel::PAN_SPEED.write(channel, speed);
    cpu.flags_move(speed);
    cpu.charge(70 + 112 + 56 + 5 * 112 + 112);
    cpu.rts()
}
