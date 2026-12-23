use crate::prelude::*;

const FADE_MODE_FADE_IN: u8 = 0x80;

pub fn sound_start_fade_in(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D70)?;

    let sound = cpu.a[6].long();
    sound_state_layout::FADE_MODE.write(sound, FADE_MODE_FADE_IN);
    cpu.flags_move(FADE_MODE_FADE_IN);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
