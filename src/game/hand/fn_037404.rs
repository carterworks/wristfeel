use crate::prelude::*;

const ROUTINE_2EC: u16 = 0x2EC;
const OTHER_ROUTINE_FRAME_STEP: u8 = 9;
const OTHER_ROUTINE_ROW_OFFSET: u32 = 4;

pub fn follower_offset_from_leader_position(cpu: &Cpu) -> Next {
    cpu.sync(0x037404)?;

    let object = cpu.a[0].long();
    let mut row_offset: u32 = 0;
    cpu.charge(28 + 84);
    if object_slot::ROUTINE.read(object) == ROUTINE_2EC {
        cpu.charge(70);
    } else {
        object_slot::FRAME.write(
            object,
            object_slot::FRAME
                .read(object)
                .wrapping_add(OTHER_ROUTINE_FRAME_STEP),
        );
        row_offset = OTHER_ROUTINE_ROW_OFFSET;
        cpu.charge(56 + 140 + 28);
    }
    cpu.d[0].set_long(row_offset);

    let row = FOLLOWER_OFFSET_BY_ROUTINE_TABLE + row_offset;
    let mut dx = frame_offset_row::DX.read(row);
    let mut dy = frame_offset_row::DY.read(row);
    cpu.charge(98 + 98 + 84);
    if follower_object::OFFSET_NEGATE.read(object) == 0 {
        cpu.charge(70);
    } else {
        dx = dx.wrapping_neg();
        dy = dy.wrapping_neg();
        cpu.charge(56 + 28 + 28);
    }
    cpu.d[1].set_word(dx);
    cpu.d[2].set_word(dy);

    let x = level_object::X.read(object);
    level_object::X.write(object, x.wrapping_add(dx));
    let y = level_object::Y.read(object);
    let moved_y = y.wrapping_add(dy);
    level_object::Y.write(object, moved_y);
    cpu.flags_add(y, dy);
    cpu.charge(112 + 112 + 112);
    cpu.rts()
}
