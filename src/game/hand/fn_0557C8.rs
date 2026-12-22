use crate::prelude::*;

const CLEAR_REQUEST: u8 = 0x80;
const LAYER_MASK: u8 = 0x7F;
const FLAGS_BIT_4: u8 = 0x10;

pub fn level_bytecode_op_set_layer(cpu: &Cpu) -> Next {
    cpu.sync(0x0557C8)?;

    let object = cpu.a[0].long();
    let operand = read_byte(cpu.a[2].long());
    cpu.a[2].advance(1);
    let flags = object_slot::FLAGS.read(object);

    let layer = if operand & CLEAR_REQUEST != 0 {
        object_slot::FLAGS.write(object, flags & !FLAGS_BIT_4);
        cpu.charge(70 + 56 + 56 + 140 + 56 + 84 + 140 + 112);
        operand & LAYER_MASK
    } else {
        object_slot::FLAGS.write(object, flags | FLAGS_BIT_4);
        cpu.charge(70 + 56 + 70 + 140 + 84 + 140 + 112);
        operand
    };
    cpu.d[1].set_byte(layer);
    object_slot::LAYER.write(object, layer);
    cpu.flags_move(layer);

    // Pushing the continuation makes the rts resume the interpreter instead of returning.
    cpu.push(LEVEL_BYTECODE_CONTINUE);

    cpu.rts()
}
