use crate::prelude::*;

const JUMP_INDEX_MASK: u8 = 0x1F;
const TABLE_INDEX_SHIFT: u8 = 4;

pub fn level_bytecode_op_set_indices(cpu: &Cpu) -> Next {
    cpu.sync(0x0557B8)?;

    let object = cpu.a[0].long();
    let operand = read_byte(cpu.a[2].long());
    cpu.a[2].advance(1);
    let jump_index = operand & JUMP_INDEX_MASK;
    let table_index = operand >> TABLE_INDEX_SHIFT;
    cpu.d[0].set_byte(jump_index);
    cpu.d[1].set_byte(table_index);
    script_object::JUMP_INDEX.write(object, jump_index);
    script_object::TABLE_INDEX.write(object, table_index);
    // X keeps the last bit the lsr.b #4 shifted out.
    cpu.x.set(operand >> (TABLE_INDEX_SHIFT - 1) & 1 != 0);
    cpu.flags_move(table_index);
    // Pushing the continuation makes the rts resume the interpreter instead of returning.
    cpu.push(LEVEL_BYTECODE_CONTINUE);

    cpu.charge(70 + 56 + 28 + 56 + 84 + 42 + 56 + 84 + 140 + 112);
    cpu.rts()
}
