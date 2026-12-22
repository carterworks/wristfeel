use crate::prelude::*;

pub fn pad_extra_buttons_copy(cpu: &Cpu) -> Next {
    cpu.sync(0x004568)?;

    let extra_buttons = cpu.d[1].word();
    cpu.d[6].set_word(extra_buttons);
    cpu.flags_move(extra_buttons);

    cpu.charge(70 + 28 + 112);
    cpu.rts()
}
