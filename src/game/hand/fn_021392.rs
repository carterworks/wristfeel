use crate::prelude::*;

const PARTNER_HELD: u8 = 3;
const PARTNER_RELEASED: u8 = 0;
const PARTNER_RAISE: u16 = 8;

pub fn routine_450_release_partner(cpu: &Cpu) -> Next {
    cpu.sync(0x021392)?;
    let object = cpu.a[0].long();
    let slot = u16::from(read_byte(
        ROUTINE_450_RELEASE_PARTNER_SLOT_TABLE
            + u32::from(routine_450_object::VARIANT.read(object)),
    ));
    let state_entry =
        short_address(ROUTINE_450_PARTNER_STATES.address).wrapping_add(u32::from(slot));
    let object_entry = short_address(ROUTINE_450_PARTNER_OBJECTS)
        .wrapping_add(u32::from(slot))
        .wrapping_add(u32::from(slot));
    let slot_offset = slot + slot;
    cpu.flags_add(slot, slot);
    cpu.d[0].set_long(u32::from(slot_offset));
    cpu.a[1].set_long(state_entry);
    cpu.a[2].set_long(object_entry);
    let partner = read_word(object_entry);
    cpu.flags_move(partner);
    cpu.charge(28 + 84 + 56 + 56 + 98 + 56 + 28 + 56 + 56);
    if partner == 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(56);
    cpu.sync(0x0213AE)?;

    let object = cpu.a[0].long();
    let partner_object = sign_extended(read_word(cpu.a[2].long()));
    cpu.a[2].set_long(partner_object);
    let partner_state = read_byte(cpu.a[1].long());
    cpu.flags_cmp(partner_state, PARTNER_HELD);
    if partner_state != PARTNER_HELD {
        cpu.charge(56 + 84 + 70 + 112);
        return cpu.rts();
    }
    write_word(
        object_slot::POSITION_X.of(partner_object),
        read_word(object_slot::POSITION_X.of(object)),
    );
    let self_y = read_word(object_slot::POSITION_Y.of(object));
    let raised_y = self_y.wrapping_sub(PARTNER_RAISE);
    cpu.flags_sub(self_y, PARTNER_RAISE);
    cpu.d[0].set_word(raised_y);
    write_word(object_slot::POSITION_Y.of(partner_object), raised_y);
    write_byte(cpu.a[1].long(), PARTNER_RELEASED);
    cpu.flags_move(PARTNER_RELEASED);
    cpu.charge(56 + 84 + 56 + 140 + 84 + 28 + 84 + 84 + 112);
    cpu.rts()
}
