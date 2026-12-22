use crate::prelude::*;

const RESTART_FRAME_INDEX: u8 = 0xFF;

pub fn level_bytecode_op_set_animation(cpu: &Cpu) -> Next {
    cpu.sync(0x0557CC)?;

    let object = cpu.a[0].long();
    let animation_number = read_byte(cpu.a[2].long());
    cpu.a[2].advance(1);
    let number_word = cpu.d[1].word() & 0xFF00 | u16::from(animation_number);
    let animation_offset = number_word.wrapping_mul(2);
    cpu.d[1].set_word(animation_offset);
    object_slot::ANIMATION.write(object, animation_offset);
    object_slot::FRAME_INDEX.write(object, RESTART_FRAME_INDEX);

    cpu.flags_move(RESTART_FRAME_INDEX);
    // X keeps the carry of the doubling: the stores after it leave X alone.
    cpu.x.set(number_word >> 15 != 0);
    // Pushing the continuation makes the rts resume the interpreter instead of returning.
    cpu.push(LEVEL_BYTECODE_CONTINUE);

    cpu.charge(70 + 56 + 28 + 84 + 112 + 140 + 112);
    cpu.rts()
}
