use crate::prelude::*;

const FADE_MODE_DONE: u8 = 2;
const FADE_MODE_FADE_OUT: u8 = 1;

pub fn sound_start_fade_out(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D6C)?;

    let sound = cpu.a[6].long();
    let mode = sound_state_layout::FADE_MODE.read(sound);

    if mode == FADE_MODE_DONE {
        cpu.flags_cmp(mode, FADE_MODE_DONE);
        cpu.charge(70 + 112 + 70 + 112);
        return cpu.rts();
    }

    sound_state_layout::FADE_MODE.write(sound, FADE_MODE_FADE_OUT);
    let fm_step = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    sound_state_layout::FM_FADE_STEP.write(sound, fm_step);
    let psg_step = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    sound_state_layout::PSG_FADE_STEP.write(sound, psg_step);
    cpu.flags_move(psg_step);

    cpu.charge(70 + 112 + 84 + 112 + 112 + 112 + 112);
    cpu.rts()
}
