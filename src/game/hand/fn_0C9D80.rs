use crate::prelude::*;

pub fn sound_load_pal_tempo(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D80)?;

    let pal = IS_PAL.read();

    if pal == 0 {
        cpu.a[4].advance(1);
        cpu.flags_move(pal);
        cpu.charge(70 + 112 + 84 + 112 + 112);
        return cpu.rts();
    }

    let tempo = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    sound_state_layout::TEMPO.write(cpu.a[6].long(), tempo);
    cpu.flags_move(tempo);

    cpu.charge(70 + 112 + 70 + 112 + 112);
    cpu.rts()
}
