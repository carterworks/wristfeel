use crate::prelude::*;

pub fn level_bytecode_op_clear_mode(cpu: &Cpu) -> Next {
    cpu.sync(0x0557F0)?;

    cpu.a[2].advance(1);
    script_object::MODE.write(cpu.a[0].long(), 0);
    cpu.flags_move(0u8);
    // Pushing the continuation makes the rts resume the interpreter instead of returning.
    cpu.push(LEVEL_BYTECODE_CONTINUE);

    cpu.charge(70 + 56 + 112 + 140 + 112);
    cpu.rts()
}
