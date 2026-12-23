use crate::prelude::*;

const WAVE_ROW_BYTES: u32 = 0x18;

pub fn routine_5dc_hold_formation(cpu: &Cpu) -> Next {
    cpu.sync(0x03D9E6)?;
    let hold = FORMATION_HOLD.read();
    if hold == 0 {
        cpu.flags_move(hold);
        cpu.charge(84 + 70 + 112);
        return cpu.rts();
    }

    let object = cpu.a[0].long();
    let index = routine_5dc_object::SPAWN_INDEX.read(object);
    let entry = FORMATION_OFFSET_TABLE.wrapping_add(sign_extended(index << 2));
    cpu.a[2].set_long(entry);

    let x = formation_offset::X
        .read(entry)
        .wrapping_add(read_word(ANCHOR_X_FIXED.address));
    write_word(object_slot::POSITION_X.of(object), x);

    let offset_y = formation_offset::Y.read(entry);
    let anchor_y = read_word(ANCHOR_Y_FIXED.address);
    let base_y = offset_y.wrapping_add(anchor_y);
    cpu.d[0].set_word(base_y);
    let sync_index = routine_5dc_object::SPAWN_INDEX.read(object);
    cpu.d[1].set_word(sync_index);
    cpu.flags_move(sync_index);
    // the add.w of anchor_y_fixed is the last instruction before the sync that sets X
    cpu.x
        .set((u32::from(offset_y) + u32::from(anchor_y)) >> 16 != 0);
    cpu.charge(84 + 56 + 84 + 84 + 70 + 56 + 84 + 84 + 84 + 84 + 84 + 84);
    cpu.sync(0x03DA12)?;

    let row = sign_extended(cpu.d[1].word()).wrapping_mul(WAVE_ROW_BYTES);
    let wave_index = (row as u16).wrapping_add(FORMATION_WAVE_PHASE.read());
    let wave_y =
        read_byte(FORMATION_WAVE_Y_TABLE.wrapping_add(sign_extended(wave_index))) as i8 as u16;
    cpu.d[1].set_long(row & 0xFFFF_0000 | u32::from(wave_y));
    let base_y = cpu.d[0].word();
    let y = base_y.wrapping_add(wave_y);
    cpu.d[0].set_word(y);
    write_word(object_slot::POSITION_Y.of(cpu.a[0].long()), y);
    cpu.flags_move(y);
    // add.w d1,d0 is the last instruction that sets X
    cpu.x
        .set((u32::from(base_y) + u32::from(wave_y)) >> 16 != 0);
    // muls.w #0x18 takes 4 cycles beyond its base: 0x18 with a 0 appended has two 0/1 transitions.
    cpu.charge(294 + 28 + 84 + 98 + 28 + 28 + 84 + 112);
    cpu.rts()
}
