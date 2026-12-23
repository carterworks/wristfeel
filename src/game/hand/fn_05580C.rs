use crate::prelude::*;

const LOW_NIBBLE: u8 = 0x0F;
const HIGH_NIBBLE: u8 = 0xF0;
const SLOT_ROTATE_RIGHT: u32 = 5;
const BIT_NUMBER_MASK: u8 = 7;

pub fn level_bytecode_op_claim_slot(cpu: &Cpu) -> Next {
    cpu.sync(0x05580C)?;

    let object = cpu.a[0].long();
    let operand = read_byte(cpu.a[2].long());
    cpu.a[2].advance(1);
    let step_count = operand & LOW_NIBBLE;
    let slot_nibble = operand & HIGH_NIBBLE;
    script_object::SLOT_NIBBLE.write(object, slot_nibble);
    script_object::STEP_COUNT.write(object, step_count);
    cpu.d[2].set_byte(step_count);

    let rotated = slot_nibble.rotate_right(SLOT_ROTATE_RIGHT);
    cpu.d[1].set_byte(rotated);
    cpu.flags_move(rotated);
    // ror leaves the last bit rotated out, the new bit 7, in C; X is untouched.
    cpu.c.set(rotated >> 7 != 0);

    let slot_bit: u8 = 1 << (rotated & BIT_NUMBER_MASK);
    let slots = LEVEL_SCENE_SLOT_BITS.read();
    LEVEL_SCENE_SLOT_BITS.write(slots | slot_bit);
    cpu.z.set(slots & slot_bit == 0);

    // Pushing the continuation makes the rts resume the interpreter instead of returning.
    cpu.push(LEVEL_BYTECODE_CONTINUE);
    cpu.charge(70 + 56 + 28 + 56 + 56 + 84 + 84 + 42 + 70 + 112 + 140 + 112);
    cpu.rts()
}
