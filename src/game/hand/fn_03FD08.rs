use crate::prelude::*;

const BOB_PHASE_MASK: u16 = 0x3F;
const PHASES_PER_ENTRY_SHIFT: u8 = 2;

pub fn object_03f0_bob_at_fixed_position(cpu: &Cpu) -> Next {
    cpu.sync(0x03FD08)?;

    let phase = OBJECT_03F0_BOB_PHASE.read().wrapping_add(1) & BOB_PHASE_MASK;
    OBJECT_03F0_BOB_PHASE.write(phase);

    let entry = phase >> PHASES_PER_ENTRY_SHIFT;
    cpu.d[1].set_word(entry);
    let dy = read_byte(OBJECT_03F0_BOB_DY_TABLE + u32::from(entry)) as i8 as u16;

    let base_y = read_word(OBJECT_03F0_Y_FIXED.address);
    let y = dy.wrapping_add(base_y);
    cpu.flags_add(dy, base_y);
    level_object::Y.write(cpu.a[0].long(), y);

    let x = read_word(OBJECT_03F0_X_FIXED.address);
    cpu.d[0].set_long(u32::from(x));
    level_object::X.write(cpu.a[0].long(), x);
    cpu.flags_move(x);

    cpu.charge(112 + 140 + 84 + 42 + 28 + 28 + 98 + 28 + 84 + 84 + 84 + 84 + 112);
    cpu.rts()
}
