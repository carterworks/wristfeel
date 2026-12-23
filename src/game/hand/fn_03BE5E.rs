use crate::prelude::*;

const STATE_MASK: u8 = 0x7F;
const SETTLED_STATE: u8 = 8;
const SIGNAL_PENDING: u32 = 1;

pub fn routine_570_object_signal_pending(cpu: &Cpu) -> Next {
    cpu.sync(0x03BE5E)?;

    cpu.a[5].set_long(sign_extended(OBJECT_03F0_OBJECT.read()));
    let state = level_object::STATE.read(cpu.a[5].long()) & STATE_MASK;
    cpu.d[0].set_word(u16::from(state));
    cpu.flags_cmp(state, SETTLED_STATE);
    if state == SETTLED_STATE {
        cpu.charge(84 + 84 + 56 + 56 + 70 + 112);
        return cpu.rts();
    }

    let signal = object_slot::SIGNAL_FLAGS.read(cpu.a[5].long());
    cpu.flags_move(signal);
    if signal == 0 {
        cpu.charge(84 + 84 + 56 + 56 + 56 + 84 + 70 + 112);
        return cpu.rts();
    }

    cpu.d[0].set_long(SIGNAL_PENDING);
    cpu.flags_move(SIGNAL_PENDING);
    cpu.charge(84 + 84 + 56 + 56 + 56 + 84 + 56 + 28 + 112);
    cpu.rts()
}
