use crate::prelude::*;

const PHASE_MASK: u8 = 0x7F;
const HALF_TURN: u16 = 0x40;
const MIRROR_BASE: u16 = 0x7F;

pub fn routine_1f0_y_from_wave_phase(cpu: &Cpu) -> Next {
    cpu.sync(0x022CA0)?;

    let mut phase = u16::from(object_y_fixed_layout::HIGH_BYTE.read(cpu.a[5].long()) & PHASE_MASK);
    if phase < HALF_TURN {
        cpu.charge(28 + 84 + 56 + 56 + 70 + 42 + 14 + 98 + 28 + 84 + 84 + 112);
    } else {
        phase = MIRROR_BASE.wrapping_sub(phase);
        cpu.charge(28 + 84 + 56 + 56 + 56 + 56 + 28 + 42 + 14 + 98 + 28 + 84 + 84 + 112);
    }
    let wave_index = phase / 2;
    let offset = read_byte(ROUTINE_1F0_WAVE_OFFSET_TABLE + u32::from(wave_index)) as i8 as u16;
    let base_y = GAMEPLAY_SHARED_COUNTER_1.read();
    let y = offset.wrapping_add(base_y);
    write_word(object_slot::POSITION_Y.of(cpu.a[0].long()), y);

    cpu.d[0].set_long(u32::from(y));
    cpu.flags_move(y);
    // X comes from the add of the base y: ext and move leave it alone.
    cpu.x.set(u32::from(offset) + u32::from(base_y) > 0xFFFF);
    cpu.rts()
}
