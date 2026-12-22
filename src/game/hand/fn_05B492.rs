use crate::prelude::*;

const FIRST_SCENE_ID: u8 = 3;
const SCENE_FLAG_BIT: u8 = 0x01;
const SCORE_PER_FLAG: u32 = 500;
const SCENES_PER_GROUP: u32 = 2;

pub fn scene_flag_score_lookup(cpu: &Cpu) -> Next {
    cpu.sync(0x05B492)?;

    cpu.d[4].set_long(0);
    let loaded_scene = SCENE_LOADED_ID.read();
    let scene_offset = u32::from(u16::from(loaded_scene).wrapping_sub(u16::from(FIRST_SCENE_ID)));
    cpu.d[0].set_long(scene_offset);
    // X is the borrow of subq.w; the counting addq.w below clears it when it runs.
    cpu.x.set(loaded_scene < FIRST_SCENE_ID);
    cpu.a[3]
        .set_long(short_address(SCENE_PROGRESS_FLAGS).wrapping_add(short_address(scene_offset)));
    cpu.d[7].set_long(SCENES_PER_GROUP - 1);
    cpu.flags_move(cpu.d[7].long());
    cpu.charge(70 + 28 + 28 + 84 + 28 + 56 + 56 + 28);

    loop {
        cpu.sync(0x05B56C)?;
        let progress_flags = read_byte(cpu.a[3].long());
        cpu.a[3].advance(1);
        cpu.charge(84);
        cpu.z.set(progress_flags & SCENE_FLAG_BIT == 0);
        if progress_flags & SCENE_FLAG_BIT != 0 {
            let count = cpu.d[4].word();
            let counted = count.wrapping_add(1);
            cpu.d[4].set_word(counted);
            cpu.flags_add(count, 1);
            cpu.charge(56 + 28);
        } else {
            cpu.charge(70);
        }
        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        if remaining == 0xFFFF {
            cpu.charge(98);
            break;
        }
        cpu.charge(70);
    }

    let flag_score = u32::from(cpu.d[4].word()) * SCORE_PER_FLAG;
    cpu.d[4].set_long(flag_score);
    cpu.flags_move(flag_score);
    cpu.charge(294 + 2 * 6 * 7 + 112);
    cpu.rts()
}
