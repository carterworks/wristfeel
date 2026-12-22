use crate::prelude::*;

pub fn decompressor_long_length_copy(cpu: &Cpu) -> Next {
    cpu.sync(0x004C92)?;
    let word = cpu.d[2].word();
    cpu.d[3].set_word(word);
    cpu.flags_move(word);
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_END_MARKER_TEST, 0x004C92)
}
