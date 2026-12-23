use crate::prelude::*;

const LAST_MIRRORED_SUBSTATE: u8 = 1;
const MIRROR_FRAME_BIT: u8 = 0x10;

pub fn routine_324_launch_by_substate(cpu: &Cpu) -> Next {
    cpu.sync(0x04D55E)?;

    let object = cpu.a[0].long();
    let index = u32::from(u16::from(level_object::SUBSTATE.read(object)) * 2);
    cpu.d[0].set_long(index);
    object_slot::VELOCITY_X.write(
        object,
        read_word(ROUTINE_324_START_VELOCITY_X_TABLE + index),
    );
    object_slot::VELOCITY_Y.write(
        object,
        read_word(ROUTINE_324_START_VELOCITY_Y_TABLE + index),
    );
    let x_offset = read_word(ROUTINE_324_START_X_OFFSET_TABLE + index);
    let y_offset = read_word(ROUTINE_324_START_Y_OFFSET_TABLE + index);
    cpu.d[1].set_word(x_offset);
    cpu.d[2].set_word(y_offset);
    let x = level_object::X.read(object);
    let moved_x = x.wrapping_add(x_offset);
    level_object::X.write(object, moved_x);
    cpu.flags_add(x, x_offset);
    cpu.charge(28 + 84 + 28 + 154 + 154 + 98 + 98 + 112);

    cpu.sync(0x04D57E)?;
    let y = level_object::Y.read(object);
    let moved_y = y.wrapping_add(y_offset);
    level_object::Y.write(object, moved_y);
    cpu.flags_add(y, y_offset);
    let substate = level_object::SUBSTATE.read(object);
    cpu.flags_cmp(substate, LAST_MIRRORED_SUBSTATE);
    cpu.charge(112 + 112);
    if substate as i8 > LAST_MIRRORED_SUBSTATE as i8 {
        cpu.charge(70);
    } else {
        let frame_low = frame_counter_layout::LOW_BYTE.read(FRAME_COUNTER.address);
        cpu.z.set(frame_low & MIRROR_FRAME_BIT == 0);
        cpu.charge(56 + 112);
        if frame_low & MIRROR_FRAME_BIT == 0 {
            cpu.charge(70);
        } else {
            let velocity_x = object_slot::VELOCITY_X.read(object);
            let mirrored = velocity_x.wrapping_neg();
            object_slot::VELOCITY_X.write(object, mirrored);
            cpu.flags_sub(0, velocity_x);
            cpu.charge(56 + 112);
        }
    }
    cpu.charge(112);
    cpu.rts()
}
