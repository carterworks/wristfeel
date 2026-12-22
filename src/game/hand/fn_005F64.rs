use crate::prelude::*;

pub fn copy_words(cpu: &Cpu) -> Next {
    cpu.sync(0x005F64)?;

    loop {
        let word = read_word(cpu.a[1].long());
        write_word(cpu.a[2].long(), word);
        cpu.a[1].advance(2);
        cpu.a[2].advance(2);
        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        cpu.flags_move(word);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(84 + 70);
        cpu.sync(0x005F64)?;
    }

    cpu.charge(84 + 98 + 112);
    cpu.rts()
}
