use crate::prelude::*;

const BOB_PHASE_MASK: u16 = 0x3F;
const PHASES_PER_OFFSET_SHIFT: u8 = 2;

pub fn bob_object_step(cpu: &Cpu) -> Next {
    cpu.sync(0x032292)?;

    let object = cpu.a[0].long();
    let phase = bob_object::BOB_PHASE.read(object).wrapping_add(1) & BOB_PHASE_MASK;
    bob_object::BOB_PHASE.write(object, phase);

    let offset_index = phase >> PHASES_PER_OFFSET_SHIFT;
    let offset = read_byte(BOB_Y_OFFSET_TABLE + u32::from(offset_index)) as i8;
    let base_y = bob_object::BASE_Y.read(object);
    let y = base_y.wrapping_add(offset as u16);
    cpu.d[0].set_word(y);
    cpu.flags_add(offset as u16, base_y);
    bob_object::Y.write(object, y);
    cpu.flags_move(y);

    cpu.charge(112 + 140 + 84 + 42 + 28 + 98 + 28 + 84 + 84 + 112);
    cpu.rts()
}
