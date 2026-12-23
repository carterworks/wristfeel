use crate::prelude::*;

const JITTER_INDEX_MASK: u8 = 0x0E;

pub fn object_place_x_by_substate_with_jitter(cpu: &Cpu) -> Next {
    cpu.sync(0x027338)?;

    let object = cpu.a[0].long();
    object_slot::POSITION_X.write(object, 0);
    object_slot::POSITION_Y.write(object, 0);

    let substate = u16::from(level_object::SUBSTATE.read(object));
    let base_index = substate * 2;
    cpu.flags_add(substate, substate);
    let base_x = read_word(OBJECT_X_BY_SUBSTATE_TABLE + u32::from(base_index));
    level_object::X.write(object, base_x);

    let frame_low = frame_counter_layout::LOW_BYTE.read(FRAME_COUNTER.address);
    let jitter_index = frame_low & JITTER_INDEX_MASK;
    let jitter = read_word(OBJECT_X_JITTER_TABLE + u32::from(jitter_index));
    cpu.d[0].set_long(u32::from(jitter));
    let x = base_x.wrapping_add(jitter);
    level_object::X.write(object, x);
    cpu.flags_add(base_x, jitter);

    cpu.charge(168 + 168 + 28 + 84 + 28 + 154 + 84 + 56 + 98 + 112 + 112);
    cpu.rts()
}
