use crate::prelude::*;

const FIRST_COMMAND: u16 = 0xE0;

pub fn channel_command(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9CD0)?;

    let command = cpu.d[5].word().wrapping_sub(FIRST_COMMAND);
    let entry_offset = command << 2;
    cpu.d[5].set_word(entry_offset);
    cpu.flags_move(entry_offset);
    // lsl.w leaves the last bit shifted out in both C and X.
    let shifted_out = command >> 14 & 1;
    cpu.c.set(shifted_out != 0);
    cpu.x.set(shifted_out != 0);

    let target = sign_extended(entry_offset).wrapping_add(0x0C9CDA) & 0xFFFFFF;
    cpu.charge(56 + 42 + 28 + 98);
    cpu.jump(target, 0x0C9CD6)
}
