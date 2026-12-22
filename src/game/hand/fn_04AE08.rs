use crate::prelude::*;

const CLAIMED_SLOT: u8 = 2;
const FREE_SLOT: u8 = 0;

pub fn routine_1d4_release_slot(cpu: &Cpu) -> Next {
    cpu.sync(0x04AE08)?;

    let slot_index = slot_claim_object::SLOT_INDEX.read(cpu.a[0].long());
    let slot_offset = u32::from(read_byte(
        ROUTINE_1D4_SLOT_OFFSET_TABLE.wrapping_add(sign_extended(slot_index)),
    ));
    cpu.d[0].set_word(slot_index);
    cpu.d[1].set_long(slot_offset);
    cpu.a[1].set_long(short_address(ROUTINE_1D4_SLOT_STATES.address).wrapping_add(slot_offset));

    let slot_state = read_byte(cpu.a[1].long());
    cpu.flags_cmp(slot_state, CLAIMED_SLOT);
    if slot_state != CLAIMED_SLOT {
        cpu.charge(28 + 84 + 56 + 98 + 56 + 84 + 70 + 112);
        return cpu.rts();
    }
    write_byte(cpu.a[1].long(), FREE_SLOT);
    cpu.flags_move(FREE_SLOT);
    cpu.charge(28 + 84 + 56 + 98 + 56 + 84 + 56 + 84 + 112);
    cpu.rts()
}
