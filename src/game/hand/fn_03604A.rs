use crate::prelude::*;

pub fn set_object_state(cpu: &Cpu) -> Next {
    cpu.sync(0x03604A)?;

    let state = cpu.d[0].byte();
    let companion = sign_extended(COMPANION_OBJECT.read());
    write_byte(object_slot::STATE.of(companion), state);
    let shared_state = u32::from(state) << 16;
    COMPANION_SHARED_STATE.write(shared_state);

    cpu.a[5].set_long(companion);
    cpu.d[0].set_long(shared_state);
    cpu.flags_move(shared_state);
    cpu.charge(84 + 84 + 112 + 28 + 112 + 112);
    cpu.rts()
}
