use crate::prelude::*;

const LATCHED_GRAB: u8 = 0x0D;
const RELEASED_STATE: u8 = 0x24;

pub fn player_release_held_11c_object(cpu: &Cpu) -> Next {
    cpu.sync(0x01E310)?;

    let player = cpu.a[0].long();
    let grab_kind = player_object_layout::GRAB_KIND.read(player);
    if grab_kind != LATCHED_GRAB {
        cpu.flags_cmp(grab_kind, LATCHED_GRAB);
        cpu.charge(112 + 70 + 112);
        return cpu.rts();
    }

    // movea.w of a short address: the register holds it sign-extended.
    let held_flags = short_address(ROUTINE_11C_HELD_FLAGS.address);
    let held = sign_extended(player_object_layout::HELD_OBJECT.read(player));
    let index = u32::from(routine_11c_object::SLOT_INDEX.read(held));
    write_byte(held_flags.wrapping_add(index), 0);
    write_byte(object_slot::STATE.of(held), RELEASED_STATE);

    cpu.a[1].set_long(held);
    cpu.a[2].set_long(held_flags);
    cpu.d[0].set_long(index);
    cpu.flags_move(RELEASED_STATE);
    cpu.charge(112 + 56 + 56 + 28 + 84 + 84 + 126 + 112 + 112);
    cpu.rts()
}
