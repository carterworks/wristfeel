use crate::prelude::*;

const KEY_ON_OFF_REGISTER: u32 = 0x28;

pub fn sound_key_off_channel(cpu: &Cpu) -> Next {
    cpu.sync(0x0C994A)?;

    let channel_register = sound_channel::CHANNEL_REGISTER.read(cpu.a[5].long());
    cpu.d[0].set_long(KEY_ON_OFF_REGISTER);
    cpu.d[1].set_byte(channel_register);
    cpu.flags_move(channel_register);

    cpu.charge(28 + 84 + 70);
    cpu.jump(SOUND_YM_WRITE_PORT_0, 0x0C9950)
}
