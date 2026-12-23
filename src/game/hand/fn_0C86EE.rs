use crate::prelude::*;

const CUT_CHANNELS: u32 = 10;
const CHANNEL_ACTIVE: u8 = 0x80;

pub fn sound_apply_duration_cuts(cpu: &Cpu) -> Next {
    cpu.sync(0x0C86EE)?;

    cpu.a[0].set_long(cpu.a[6].long().wrapping_add(SOUND_CHANNELS - SOUND_STATE));
    cpu.d[0].set_long(SOUND_CHANNEL_SIZE);
    cpu.d[1].set_long(CUT_CHANNELS - 1);
    cpu.flags_move(cpu.d[1].long());
    cpu.charge(56 + 28 + 28);
    for _ in 0..CUT_CHANNELS {
        cpu.sync(0x0C86F6)?;
        let channel = cpu.a[0].long();
        let flags = sound_channel::FLAGS.read(channel);
        cpu.flags_move(flags);
        cpu.charge(56);
        if flags & CHANNEL_ACTIVE == 0 {
            cpu.charge(70);
        } else {
            let cut = sound_channel::DURATION_CUT.read(channel);
            cpu.flags_move(cut);
            cpu.charge(56 + 84);
            if cut == 0 {
                cpu.charge(70);
            } else {
                cpu.d[2].set_byte(cut);
                let duration = sound_channel::DURATION.read(channel);
                let difference = cut.wrapping_sub(duration);
                cpu.flags_cmp(cut, duration);
                cpu.charge(84 + 84 + 84);
                if difference & 0x80 == 0 {
                    cpu.charge(70);
                } else {
                    let shortened = duration.wrapping_sub(cut);
                    sound_channel::DURATION.write(channel, shortened);
                    cpu.flags_sub(duration, cut);
                    sound_channel::DURATION_CUT.write(channel, 0);
                    cpu.flags_move(0u8);
                    cpu.charge(84 + 112 + 112);
                }
            }
        }
        cpu.a[0].advance(SOUND_CHANNEL_SIZE);
        let count = cpu.d[1].word().wrapping_sub(1);
        cpu.d[1].set_word(count);
        cpu.charge(56);
        if count != 0xFFFF {
            cpu.charge(70);
        } else {
            cpu.charge(98);
        }
    }
    cpu.charge(112);
    cpu.rts()
}
