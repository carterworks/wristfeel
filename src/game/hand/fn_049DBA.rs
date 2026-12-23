use crate::prelude::*;

const STATE_SIGNALLED: u8 = 0x0C;

pub fn gameplay_f_object_state_3_on_low_signal(cpu: &Cpu) -> Next {
    cpu.sync(0x049DBA)?;

    let object = cpu.a[0].long();
    let high_signal = read_byte(object_slot::SIGNAL_FLAGS.of(object));
    if high_signal != 0 {
        cpu.flags_move(high_signal);
        cpu.charge(84 + 70 + 112);
        return cpu.rts();
    }

    let signals = object_slot::SIGNAL_FLAGS.read(object);
    if signals == 0 {
        cpu.flags_move(signals);
        cpu.charge(84 + 56 + 84 + 70 + 112);
        return cpu.rts();
    }

    write_byte(object_slot::STATE.of(object), STATE_SIGNALLED);
    cpu.flags_move(STATE_SIGNALLED);
    cpu.charge(84 + 56 + 84 + 56 + 112 + 112);
    cpu.rts()
}
