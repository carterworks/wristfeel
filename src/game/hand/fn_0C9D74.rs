use crate::prelude::*;

pub fn sound_load_bend_enable(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D74)?;

    let sound = cpu.a[6].long();
    let value = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    sound_state_layout::BEND_ENABLE.write(sound, value);
    cpu.flags_move(value);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
