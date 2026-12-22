use crate::prelude::*;

const MUSIC_CHANNEL_COUNT: u32 = 10;

pub fn sound_broadcast_duration_multiplier(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D68)?;
    cpu.charge(70);

    cpu.a[0].set_long(cpu.a[6].long().wrapping_add(SOUND_CHANNELS - SOUND_STATE));

    let duration_multiplier = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    cpu.d[0].set_byte(duration_multiplier);
    cpu.flags_move(duration_multiplier);

    cpu.d[1].set_long(SOUND_CHANNEL_SIZE);
    cpu.flags_move(cpu.d[1].long());

    let mut remaining = MUSIC_CHANNEL_COUNT - 1;
    cpu.d[2].set_long(remaining);
    cpu.flags_move(remaining);
    cpu.charge(56 + 56 + 28 + 28);

    loop {
        cpu.sync(0x0CA26C)?;
        sound_channel::NOTE_MULTIPLIER.write(cpu.a[0].long(), duration_multiplier);
        cpu.flags_move(duration_multiplier);
        cpu.a[0].advance(SOUND_CHANNEL_SIZE);
        let more = remaining != 0;
        remaining = remaining.wrapping_sub(1) & 0xFFFF;
        cpu.d[2].set_long(remaining);
        if !more {
            cpu.charge(84 + 56 + 98);
            break;
        }
        cpu.charge(84 + 56 + 70);
    }

    cpu.charge(112);
    cpu.rts()
}
