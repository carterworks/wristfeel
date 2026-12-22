use crate::prelude::*;

pub fn follower_object_place_by_frame(cpu: &Cpu) -> Next {
    cpu.sync(0x02D9F6)?;

    let object = cpu.a[0].long();
    cpu.a[1].set_long(sign_extended(follower_object::LEADER.read(object)));
    let leader_x = level_object::X.read(cpu.a[1].long());
    let leader_y = level_object::Y.read(cpu.a[1].long());

    let frame = u16::from(object_slot::FRAME.read(object));
    let offset_index = u32::from(frame * 2);
    cpu.flags_add(frame, frame);
    cpu.d[0].set_long(offset_index);

    let y = leader_y.wrapping_add(read_word(FOLLOWER_Y_OFFSET_BY_FRAME_TABLE + offset_index));
    let offset_x = read_word(FOLLOWER_X_OFFSET_BY_FRAME_TABLE + offset_index);
    let x = leader_x.wrapping_add(offset_x);
    cpu.flags_add(leader_x, offset_x);
    cpu.d[1].set_word(x);
    cpu.d[2].set_word(y);
    level_object::X.write(object, x);
    level_object::Y.write(object, y);
    cpu.flags_move(y);

    cpu.charge(84 + 84 + 84 + 28 + 84 + 28 + 98 + 98 + 84 + 84 + 112);
    cpu.rts()
}
