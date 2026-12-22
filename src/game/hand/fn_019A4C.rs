use crate::prelude::*;

const DIRECTION_NEGATIVE_FROM: u8 = 2;
const DIRECTION_VERTICAL_BIT: u8 = 0x01;
const DIRECTION_UP: u8 = 3;
const LEVEL_FLAG_BIT_3: u8 = 0x08;
const ANGLE_TARGET_AFTER_UP: u8 = 0xC0;

pub fn player_step_position_by_direction(cpu: &Cpu) -> Next {
    cpu.sync(0x019A4C)?;

    let object = cpu.a[0].long();
    let direction = cpu.d[0].byte();
    let mut step = cpu.d[3].word();
    cpu.charge(56);
    if direction < DIRECTION_NEGATIVE_FROM {
        cpu.charge(70);
    } else {
        step = step.wrapping_neg();
        cpu.d[3].set_word(step);
        cpu.charge(56 + 28);
    }
    cpu.charge(70);

    if direction & DIRECTION_VERTICAL_BIT == 0 {
        let x = player_object_layout::X.read(object);
        let moved_x = x.wrapping_add(step);
        player_object_layout::X.write(object, moved_x);
        cpu.flags_add(x, step);
        cpu.charge(56 + 112 + 112);
        return cpu.rts();
    }

    let y = player_object_layout::Y.read(object);
    let moved_y = y.wrapping_add(step);
    player_object_layout::Y.write(object, moved_y);
    cpu.flags_add(y, step);
    cpu.charge(70 + 112);
    cpu.flags_cmp(direction, DIRECTION_UP);
    if direction != DIRECTION_UP {
        cpu.charge(56 + 70 + 112);
        return cpu.rts();
    }

    let level_flag = player_object_layout::LEVEL_FLAG.read(object);
    player_object_layout::LEVEL_FLAG.write(object, level_flag & !LEVEL_FLAG_BIT_3);
    cpu.z.set(level_flag & LEVEL_FLAG_BIT_3 == 0);
    if level_flag & LEVEL_FLAG_BIT_3 == 0 {
        cpu.charge(56 + 56 + 140 + 70 + 112);
        return cpu.rts();
    }

    OBJECT_ANGLE_TARGET.write(ANGLE_TARGET_AFTER_UP);
    cpu.flags_move(ANGLE_TARGET_AFTER_UP);
    cpu.charge(56 + 56 + 140 + 56 + 140 + 112);
    cpu.rts()
}
