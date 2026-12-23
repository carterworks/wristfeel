use crate::prelude::*;

pub fn paired_object_test_partner_frame(cpu: &Cpu) -> Next {
    cpu.sync(0x04B22A)?;

    let pair_index = paired_object::PAIR_INDEX.read(cpu.a[0].long());
    let slot_offset = pair_index.wrapping_add(pair_index);
    // lea of a short address: the register holds it sign-extended.
    let slots = short_address(PAIRED_OBJECT_SLOTS.address);
    let partner = sign_extended(read_word(slots.wrapping_add(sign_extended(slot_offset))));
    let partner_frame = object_slot::FRAME.read(partner);

    cpu.d[0].set_word(slot_offset);
    cpu.a[1].set_long(partner);
    cpu.flags_move(partner_frame);
    // X survives from doubling the index: tst leaves X alone.
    cpu.x.set(pair_index >> 15 != 0);
    cpu.charge(84 + 28 + 56 + 98 + 84 + 112);
    cpu.rts()
}
