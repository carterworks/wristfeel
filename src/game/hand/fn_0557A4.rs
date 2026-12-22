use crate::prelude::*;

const END_OF_COMMANDS: u8 = 0x80;

pub fn level_bytecode_run(cpu: &Cpu) -> Next {
    cpu.sync(0x0557A4)?;

    let cursor = script_object::SCRIPT_CURSOR.read(cpu.a[0].long());
    let command = read_byte(cursor);
    cpu.a[2].set_long(cursor.wrapping_add(1));
    cpu.d[1].set_long(u32::from(command));
    cpu.flags_move(command);

    if command & END_OF_COMMANDS != 0 {
        cpu.charge(112 + 28 + 56 + 70);
        return cpu.jump(SCRIPT_OBJECT_UPDATE, 0x0557AC);
    }
    let target = 0x0557B8 + u32::from(command);
    cpu.charge(112 + 28 + 56 + 56 + 98);
    cpu.jump(target, 0x0557AE)
}
