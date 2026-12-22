use crate::prelude::*;

const SET_REQUEST: u8 = 0x80;
const BIT_NUMBER_MASK: u8 = 0x7F;
const BYTE_BIT_COUNT: u8 = 8;

pub fn level_bytecode_op_set_or_clear_flags_bit(cpu: &Cpu) -> Next {
    cpu.sync(0x0557C4)?;

    let object = cpu.a[0].long();
    let operand = read_byte(cpu.a[2].long());
    cpu.a[2].advance(1);
    let flags = object_slot::FLAGS.read(object);
    cpu.charge(70 + 56 + 112 + 140 + 112);

    let mut bit_number = operand;
    if operand & SET_REQUEST != 0 {
        bit_number = operand & BIT_NUMBER_MASK;
        cpu.flags_move(bit_number);
        cpu.charge(56 + 56);
    } else {
        cpu.flags_move(operand);
        cpu.charge(70);
    }
    cpu.d[1].set_byte(bit_number);

    let mask: u8 = 1 << (bit_number % BYTE_BIT_COUNT);
    cpu.z.set(flags & mask == 0);
    if operand & SET_REQUEST != 0 {
        object_slot::FLAGS.write(object, flags | mask);
    } else {
        object_slot::FLAGS.write(object, flags & !mask);
    }

    // Pushing the continuation makes the rts resume the interpreter instead of returning.
    cpu.push(LEVEL_BYTECODE_CONTINUE);

    cpu.rts()
}
