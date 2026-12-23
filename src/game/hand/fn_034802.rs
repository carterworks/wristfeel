use crate::prelude::*;

const STOPPED_STATE: u8 = 8;

pub fn chain_object_stop_when_next_inactive(cpu: &Cpu) -> Next {
    cpu.sync(0x034802)?;

    let object = cpu.a[0].long();
    let next = sign_extended(object_slot::NEXT.read(object));
    let next_active = read_byte(chain_object_layout::ACTIVE.of(next));
    cpu.a[1].set_long(next);

    if next_active != 0 {
        cpu.flags_move(next_active);
        cpu.charge(70 + 84 + 84 + 70 + 112);
        return cpu.rts();
    }

    chain_object_layout::ACTIVE.write(object, 0);
    level_object::STATE.write(object, STOPPED_STATE);
    cpu.flags_move(STOPPED_STATE);

    cpu.charge(70 + 84 + 84 + 56 + 112 + 112 + 112);
    cpu.rts()
}
