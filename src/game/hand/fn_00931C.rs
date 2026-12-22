use crate::prelude::*;

const NO_AREA: u16 = 0x0E;
const AREA_LONGS: u16 = 14;

pub fn area_state_init(cpu: &Cpu) -> Next {
    cpu.sync(0x00931C)?;
    PLAYER_AREA_PREVIOUS.write(NO_AREA);
    let act = SCENE_ACT.read();
    if act != 0 {
        cpu.flags_move(act);
        cpu.charge(112 + 84 + 70);
        cpu.sync(0x009356)?;

        let area = PLAYER_AREA_INDEX.read();
        cpu.d[0].set_word(area);
        let flags = short_address(AREA_STATE_FLAGS);
        cpu.a[2].set_long(flags);
        let initial_flag =
            read_byte(AREA_STATE_FLAGS_INITIAL_TABLE.wrapping_add(sign_extended(area)));
        cpu.d[1].set_byte(initial_flag);
        let flag = read_byte(flags.wrapping_add(sign_extended(area)));
        if flag == 0 {
            cpu.flags_move(flag);
            cpu.charge(84 + 56 + 98 + 98 + 70);
        } else {
            write_byte(flags.wrapping_add(sign_extended(area)), initial_flag);
            let offset = area << 2;
            cpu.d[0].set_word(offset);
            let source = AREA_PARAMETER_LONGS_INITIAL_TABLE.wrapping_add(sign_extended(offset));
            cpu.a[1].set_long(source);
            let longs = short_address(AREA_PARAMETER_LONGS);
            cpu.a[2].set_long(longs);
            let parameter = read_long(source);
            write_long(longs.wrapping_add(sign_extended(offset)), parameter);
            cpu.flags_move(parameter);
            // lsl.w #2 is the last instruction before the sync that sets X
            cpu.x.set(area >> 14 & 1 != 0);
            cpu.charge(84 + 56 + 98 + 98 + 56 + 98 + 70 + 84 + 56 + 182);
        }
        cpu.sync(0x00937A)?;

        let area = PLAYER_AREA_INDEX.read();
        let word_offset = area.wrapping_add(area);
        let shared = read_word(AREA_SHARED_VALUE_TABLE.wrapping_add(sign_extended(word_offset)));
        write_word(GAMEPLAY_SHARED_VALUE.address, shared);
        let swapped = u32::from(shared) << 16;
        cpu.d[0].set_long(swapped);
        write_long(EFFECT_X_FIXED.address, swapped);
        cpu.flags_move(swapped);
        // add.w d0,d0 is the last instruction that sets X
        cpu.x.set((u32::from(area) + u32::from(area)) >> 16 != 0);
        cpu.charge(28 + 84 + 28 + 98 + 84 + 28 + 112 + 112);
        return cpu.rts();
    }

    PLAYER_AREA_INDEX.write(0);
    cpu.a[1].set_long(AREA_PARAMETER_LONGS_INITIAL_TABLE);
    cpu.a[2].set_long(short_address(AREA_PARAMETER_LONGS));
    cpu.d[5].set_word(AREA_LONGS - 1);
    cpu.flags_move(AREA_LONGS - 1);
    cpu.charge(112 + 84 + 56 + 112 + 84 + 56 + 56);
    loop {
        cpu.sync(0x00933C)?;
        let parameter = read_long(cpu.a[1].long());
        write_long(cpu.a[2].long(), parameter);
        cpu.a[1].advance(4);
        cpu.a[2].advance(4);
        cpu.flags_move(parameter);
        let remaining = cpu.d[5].word().wrapping_sub(1);
        cpu.d[5].set_word(remaining);
        if remaining == 0xFFFF {
            cpu.charge(140 + 98);
            break;
        }
        cpu.charge(140 + 70);
    }

    let source = AREA_STATE_FLAGS_INITIAL_TABLE;
    let flags = short_address(AREA_STATE_FLAGS);
    let mut last: u32 = 0;
    for offset in (0..AREA_STATE_FLAGS_INITIAL_TABLE_SIZE).step_by(4) {
        last = read_long(source + offset);
        write_long(flags.wrapping_add(offset), last);
    }
    cpu.a[1].set_long(source + AREA_STATE_FLAGS_INITIAL_TABLE_SIZE);
    cpu.a[2].set_long(flags.wrapping_add(AREA_STATE_FLAGS_INITIAL_TABLE_SIZE));
    cpu.flags_move(last);
    cpu.charge(84 + 56 + 140 + 140 + 140 + 140 + 112);
    cpu.rts()
}
