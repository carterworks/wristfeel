use crate::prelude::*;

const FIRST_FLAGGED_SUBSTATE: u8 = 2;

pub fn routine_11c_clear_substate_flag(cpu: &Cpu) -> Next {
    cpu.sync(0x04A054)?;

    let substate = level_object::SUBSTATE.read(cpu.a[0].long());
    cpu.d[0].set_long(u32::from(substate));
    if (substate as i8) < FIRST_FLAGGED_SUBSTATE as i8 {
        cpu.flags_cmp(substate, FIRST_FLAGGED_SUBSTATE);
        cpu.charge(28 + 84 + 56 + 56 + 112);
        return cpu.rts();
    }

    let flag_index = u32::from(substate.wrapping_sub(FIRST_FLAGGED_SUBSTATE));
    cpu.flags_sub(substate, FIRST_FLAGGED_SUBSTATE);
    cpu.d[0].set_long(flag_index);
    cpu.a[1]
        .set_long(short_address(ROUTINE_11C_SUBSTATE_2_3_FLAGS.address).wrapping_add(flag_index));
    write_byte(cpu.a[1].long(), 0);
    cpu.flags_move(0u8);

    cpu.charge(28 + 84 + 56 + 70 + 28 + 56 + 56 + 84 + 112);
    cpu.rts()
}
