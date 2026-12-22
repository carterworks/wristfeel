use crate::prelude::*;

pub fn sound_load_tempo(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D02)?;

    let driver = cpu.a[6].long();
    let tempo = read_byte(cpu.a[4].long());
    sound_state_layout::TEMPO.write(driver, tempo);
    // The original reads the stream byte a second time for the fraction.
    let tempo_fraction = read_byte(cpu.a[4].long());
    cpu.a[4].advance(1);
    sound_state_layout::TEMPO_FRACTION.write(driver, tempo_fraction);
    cpu.flags_move(tempo_fraction);

    cpu.charge(70 + 112 + 112 + 112);
    cpu.rts()
}
