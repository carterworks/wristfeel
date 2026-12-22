use crate::prelude::*;

pub fn object_size_from_pair_table(cpu: &Cpu) -> Next {
    cpu.sync(0x0489F0)?;

    let object = cpu.a[0].long();
    let mut pair = OBJECT_SIZE_PAIR_TABLE.wrapping_add(sign_extended(cpu.d[0].word()));
    object_slot::SIZE_B.write(object, read_word(pair));
    pair = pair.wrapping_add(2);
    let size_a = read_word(pair);
    object_slot::SIZE_A.write(object, size_a);
    cpu.a[2].set_long(pair);
    cpu.flags_move(size_a);

    cpu.charge(84 + 56 + 112 + 112 + 112);
    cpu.rts()
}
