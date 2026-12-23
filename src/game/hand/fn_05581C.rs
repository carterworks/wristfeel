use crate::prelude::*;

const ANIMATION_ENDED_BIT: u8 = 0x04;

pub fn level_bytecode_op_set_frame(cpu: &Cpu) -> Next {
    cpu.sync(0x05581C)?;

    let object = cpu.a[0].long();
    let frame = read_byte(cpu.a[2].long());
    cpu.a[2].advance(1);
    object_slot::FRAME.write(object, frame);
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags | ANIMATION_ENDED_BIT);
    cpu.flags_move(frame);
    cpu.z.set(flags & ANIMATION_ENDED_BIT == 0);
    // Pushing the continuation makes the rts resume the interpreter instead of returning.
    cpu.push(LEVEL_BYTECODE_CONTINUE);

    cpu.charge(70 + 112 + 140 + 140 + 112);
    cpu.rts()
}
