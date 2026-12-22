use crate::prelude::*;

const PATROL_TILE_BASE: u16 = 0x60E2;
const HALF_WIDTH: u16 = 8;
const BOX_TOP: u16 = 0;
const BOX_BOTTOM: u16 = 0x400;
const RESUME_STATE: u8 = 0x18;

pub fn routine_40_set_patrol_bounds(cpu: &Cpu) -> Next {
    cpu.sync(0x024698)?;

    let object = cpu.a[0].long();
    object_slot::SCRIPT.write(object, ROUTINE_40_PATROL_SPRITE_SCRIPT);
    object_slot::TILE_BASE.write(object, PATROL_TILE_BASE);
    object_slot::FRAME.write(object, 0);
    object_slot::ANIMATION.write(object, 0);
    let x = read_word(object_slot::POSITION_X.of(object));
    let left = x.wrapping_sub(HALF_WIDTH);
    cpu.d[0].set_word(left);
    cpu.flags_sub(x, HALF_WIDTH);
    cpu.charge(168 + 112 + 112 + 112 + 84 + 28);

    cpu.sync(0x0246B8)?;

    patrol_object::X_MIN.write(object, left);
    let right = left.wrapping_add(2 * HALF_WIDTH);
    cpu.d[0].set_word(right);
    patrol_object::X_MAX.write(object, right);
    patrol_object::Y_MIN.write(object, BOX_TOP);
    patrol_object::Y_MAX.write(object, BOX_BOTTOM);
    state_timer_object::RESUME_STATE.write(object, RESUME_STATE);
    // X comes from the addi; the moves after it leave X alone.
    cpu.flags_add(left, 2 * HALF_WIDTH);
    cpu.flags_move(RESUME_STATE);
    cpu.charge(84 + 56 + 84 + 112 + 112 + 112 + 112);
    cpu.rts()
}
