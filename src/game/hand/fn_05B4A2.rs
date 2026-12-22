use crate::prelude::*;

pub fn level_load_score_d4(cpu: &Cpu) -> Next {
    cpu.sync(0x05B4A2)?;

    let current_score = SCORE.read();
    cpu.d[4].set_long(current_score);
    cpu.flags_move(current_score);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
