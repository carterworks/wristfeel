use crate::prelude::*;

pub fn sound_load_sequence_command_state(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9CE2)?;

    let sound = cpu.a[6].long();
    let value = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    sound_state_layout::SEQUENCE_COMMAND_STATE.write(sound, value);
    cpu.flags_move(value);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
