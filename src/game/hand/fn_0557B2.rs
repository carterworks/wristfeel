use crate::prelude::*;

pub fn level_bytecode_continue(cpu: &Cpu) -> Next {
    cpu.sync(0x0557B2)?;

    let script = cpu.a[2].long();
    script_object::SCRIPT_CURSOR.write(cpu.a[0].long(), script);
    cpu.flags_move(script);

    cpu.charge(112 + 70);
    cpu.jump(LEVEL_BYTECODE_RUN, 0x0557B6)
}
