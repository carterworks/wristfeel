use crate::prelude::*;

const PART_ROUTINE: u16 = 0x32C;
const PART_FRAME: u8 = 1;
const UPPER_PART_DROP: u16 = 0x1A;
const LOWER_PART_DROP: u16 = 0x3B;
const UPPER_PART_REACH: u16 = 0x10;

pub fn routine_328_init_part(cpu: &Cpu) -> Next {
    cpu.sync(0x04D428)?;
    let parent = cpu.a[0].long();
    let part = cpu.a[1].long();
    object_slot::ROUTINE.write(part, PART_ROUTINE);
    routine_328_object::PART_INDEX.write(part, cpu.d[0].byte());
    routine_328_object::CONTACT_WORD.write(part, routine_328_object::CONTACT_WORD.read(parent));
    object_slot::TILE_BASE.write(part, object_slot::TILE_BASE.read(parent));
    object_slot::FRAME.write(part, PART_FRAME);
    level_object::X.write(part, level_object::X.read(parent));
    let y = level_object::Y.read(parent);
    level_object::Y.write(part, y);
    cpu.flags_move(y);
    cpu.charge(84 + 84 + 140 + 140 + 112 + 140 + 140);
    cpu.sync(0x04D44E)?;

    let parent = cpu.a[0].long();
    let part = cpu.a[1].long();
    routine_328_object::X_MAX.write(part, level_object::X.read(parent));
    routine_328_object::X_MIN.write(part, level_object::X.read(parent));
    let part_index = cpu.d[0].word();
    cpu.flags_move(part_index);
    let part_y = level_object::Y.read(part);
    if part_index != 0 {
        let lowered_y = part_y.wrapping_add(LOWER_PART_DROP);
        level_object::Y.write(part, lowered_y);
        cpu.flags_add(part_y, LOWER_PART_DROP);
        cpu.charge(140 + 140 + 28 + 56 + 140 + 112);
        return cpu.rts();
    }
    cpu.d[0].set_word(UPPER_PART_REACH);
    let lowered_y = part_y.wrapping_add(UPPER_PART_DROP);
    level_object::Y.write(part, lowered_y);
    cpu.flags_add(part_y, UPPER_PART_DROP);
    let x_max = routine_328_object::X_MAX.read(part);
    let widened_max = x_max.wrapping_add(UPPER_PART_REACH);
    routine_328_object::X_MAX.write(part, widened_max);
    cpu.flags_add(x_max, UPPER_PART_REACH);
    let x_min = routine_328_object::X_MIN.read(part);
    let widened_min = x_min.wrapping_sub(UPPER_PART_REACH);
    routine_328_object::X_MIN.write(part, widened_min);
    cpu.flags_sub(x_min, UPPER_PART_REACH);
    cpu.charge(140 + 140 + 28 + 70 + 56 + 140 + 112 + 112 + 112);
    cpu.rts()
}
