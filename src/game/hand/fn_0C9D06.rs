use crate::prelude::*;

pub fn sound_queue_command_from_sequence(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D06)?;

    let sound = cpu.a[6].long();
    let value = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    write_byte(sound_state_layout::COMMAND_QUEUE.of(sound), value);
    cpu.flags_move(value);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
