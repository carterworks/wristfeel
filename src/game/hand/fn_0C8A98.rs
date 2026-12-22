use crate::prelude::*;

fn count_down(cpu: &Cpu, remaining: u32) -> u32 {
    let next = remaining.wrapping_sub(1) & 0xFF;
    cpu.d[1].set_byte(next as u8);
    cpu.flags_sub(remaining as u8, 1);
    next
}

pub fn sound_set_note_duration(cpu: &Cpu) -> Next {
    cpu.sync(0x0C8A98)?;

    let note_length = cpu.d[5].byte();
    let mut duration = note_length;
    cpu.d[0].set_byte(duration);
    let multiplier = u32::from(sound_channel::NOTE_MULTIPLIER.read(cpu.a[5].long()));
    let mut remaining = count_down(cpu, multiplier);
    cpu.charge(28 + 84 + 28);

    loop {
        cpu.sync(0x0C8AA0)?;
        if remaining == 0 {
            break;
        }
        duration = duration.wrapping_add(note_length);
        cpu.d[0].set_byte(duration);
        remaining = count_down(cpu, remaining);
        cpu.charge(56 + 28 + 70 + 28);
    }

    sound_channel::DURATION_RELOAD.write(cpu.a[5].long(), duration);
    sound_channel::DURATION.write(cpu.a[5].long(), duration);
    cpu.flags_move(duration);
    cpu.charge(70 + 84 + 84 + 112);
    cpu.rts()
}
