use crate::prelude::*;

const TOP_MARGIN: u16 = 0x20;
const SINK_VELOCITY: u16 = 0x200;
const BRAKE_STEP: u16 = 0xFF80;

pub fn object_sink_then_brake_y(cpu: &Cpu) -> Next {
    cpu.sync(0x0291FE)?;

    let object = cpu.a[0].long();
    let y = read_word(object_slot::POSITION_Y.of(object));
    let top = y.wrapping_sub(TOP_MARGIN);
    let surface = read_word(GAMEPLAY_SHARED_VALUE.address);
    cpu.d[0].set_word(top);
    cpu.charge(84 + 56 + 84);

    if (top as i16) <= surface as i16 {
        object_slot::VELOCITY_Y.write(object, SINK_VELOCITY);
        // X comes from the subi; the cmp and the move leave it.
        cpu.flags_sub(y, TOP_MARGIN);
        cpu.flags_move(SINK_VELOCITY);
        cpu.charge(56 + 112 + 70 + 112);
        return cpu.rts();
    }

    cpu.charge(70 + 84);
    let top_y = patrol_object::Y_MIN.read(object);
    if (top as i16) < top_y as i16 {
        cpu.flags_sub(y, TOP_MARGIN);
        cpu.flags_cmp(top, top_y);
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    let lower_top = top.wrapping_sub(TOP_MARGIN);
    cpu.d[0].set_word(lower_top);
    cpu.charge(56 + 56 + 84);
    if (lower_top as i16) <= surface as i16 {
        cpu.flags_sub(top, TOP_MARGIN);
        cpu.flags_cmp(lower_top, surface);
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    let velocity = object_slot::VELOCITY_Y.read(object);
    let braked = velocity.wrapping_add(BRAKE_STEP);
    object_slot::VELOCITY_Y.write(object, braked);
    cpu.flags_add(velocity, BRAKE_STEP);
    cpu.charge(56 + 140 + 112);
    cpu.rts()
}
