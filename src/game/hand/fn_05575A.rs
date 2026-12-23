use crate::prelude::*;

const COUNT_MASK: u16 = 0x0FFF;
const ROW_MASK: u16 = 0xF000;
const PHASE_MASK: u16 = 0x7;
const ROW_ROTATE: u32 = 7;

pub fn level_scene_camera_shake_step(cpu: &Cpu) -> Next {
    cpu.sync(0x05575A)?;

    let effect = cpu.a[3].long();
    let target = cpu.a[2].long();
    let effect_word = read_word(effect);
    let count = effect_word & COUNT_MASK;
    let row = effect_word & ROW_MASK;
    let remaining = count.wrapping_sub(1);
    cpu.flags_sub(count, 1);
    cpu.charge(56 + 28 + 56 + 56 + 28);
    if remaining != 0 {
        cpu.charge(70);
    } else {
        let flag_bit: u8 = 1 << (cpu.d[2].long() & 7);
        let flags = SCENE_FLAGS.read();
        cpu.z.set(flags & flag_bit == 0);
        SCENE_FLAGS.write(flags & !flag_bit);
        cpu.charge(56 + 112);
    }

    let stored = remaining | row;
    write_word(effect, stored);
    let phase = stored & PHASE_MASK;
    let rotated_row = row.rotate_left(ROW_ROTATE);
    cpu.d[1].set_word(rotated_row);
    let index = phase.wrapping_add(rotated_row);
    let offset = read_byte(LEVEL_SCENE_SHAKE_OFFSET_TABLE.wrapping_add(sign_extended(index))) as i8;
    let extended = offset as u16;
    cpu.d[0].set_word(extended);
    let value = read_word(target);
    let moved = value.wrapping_add(extended);
    write_word(target, moved);
    cpu.flags_add(value, extended);
    cpu.charge(28 + 56 + 56 + 42 + 98 + 28 + 98 + 28 + 84 + 112);
    cpu.rts()
}
