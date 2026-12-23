use crate::prelude::*;

pub fn decompressor_literal_copy(cpu: &Cpu) -> Next {
    cpu.sync(0x004C44)?;
    let literal = read_byte(cpu.a[0].long());
    cpu.a[0].advance(1);
    write_byte(cpu.a[1].long(), literal);
    cpu.a[1].advance(1);
    cpu.flags_move(literal);
    cpu.charge(84);
    cpu.jump(DECOMPRESSOR_COMMAND_BIT_COUNT, 0x004C44)
}
