use crate::prelude::*;

const PATROL_ROUTINE: u16 = 0x4F4;
const START_FRAME: u8 = 5;
const OFFSET_X: u16 = 0x24;
const OFFSET_Y: u16 = 4;

pub fn linked_object_become_routine_4f4(cpu: &Cpu) -> Next {
    cpu.sync(0x048BDE)?;

    let parent = cpu.a[0].long();
    let object = sign_extended(object_slot::NEXT.read(parent));
    cpu.a[1].set_long(object);
    object_slot::ROUTINE.write(object, PATROL_ROUTINE);
    object_slot::FRAME.write(object, START_FRAME);
    let parent_y = level_object::Y.read(parent);
    let x = level_object::X.read(parent).wrapping_add(OFFSET_X);
    let y = parent_y.wrapping_add(OFFSET_Y);
    cpu.d[0].set_word(x);
    cpu.d[1].set_word(y);
    level_object::X.write(object, x);
    level_object::Y.write(object, y);
    cpu.flags_move(y);
    // X keeps the carry of the addq.w: the moves after it leave X alone.
    cpu.x
        .set(u32::from(parent_y) + u32::from(OFFSET_Y) > 0xFFFF);
    cpu.charge(84 + 84 + 112 + 84 + 84 + 56 + 28 + 84 + 84);

    cpu.sync(0x048C02)?;

    let parent = cpu.a[0].long();
    let object = cpu.a[1].long();
    patrol_object::X_MAX.write(object, level_object::X.read(parent));
    patrol_object::X_MIN.write(object, level_object::X.read(parent));
    patrol_object::Y_MIN.write(object, level_object::Y.read(parent));
    let box_y = level_object::Y.read(parent);
    patrol_object::Y_MAX.write(object, box_y);
    cpu.flags_move(box_y);
    cpu.charge(140 + 140 + 140 + 140 + 112);
    cpu.rts()
}
