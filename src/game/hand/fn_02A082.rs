use crate::prelude::*;

const SIGNALLED: u16 = 1;

pub fn counted_group_object_signal_if_act_byte(cpu: &Cpu) -> Next {
    cpu.sync(0x02A082)?;

    let object = cpu.a[0].long();
    let group = u32::from(counted_group_object::GROUP_INDEX.read(object));
    // movea.w of a short address: the register holds it sign-extended.
    let act_byte_address = short_address(ACT_PARAMETER_BYTES.address).wrapping_add(group);
    let act_byte = read_byte(act_byte_address);

    cpu.a[1].set_long(act_byte_address);
    cpu.d[0].set_long(group);
    if act_byte == 0 {
        cpu.flags_move(act_byte);
        cpu.charge(56 + 28 + 84 + 56 + 56 + 70 + 112);
    } else {
        object_slot::SIGNAL_FLAGS.write(object, SIGNALLED);
        cpu.flags_move(SIGNALLED);
        cpu.charge(56 + 28 + 84 + 56 + 56 + 56 + 112 + 112);
    }
    cpu.rts()
}
