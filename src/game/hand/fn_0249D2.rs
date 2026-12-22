use crate::prelude::*;

pub fn object_animation_from_frame(cpu: &Cpu) -> Next {
    cpu.sync(0x0249D2)?;

    let object = cpu.a[0].long();
    let row_offset = u32::from(u16::from(object_slot::FRAME.read(object)) * 2);
    cpu.d[0].set_long(row_offset);
    let animation = read_word(FRAME_ANIMATION_OFFSET_TABLE + row_offset);
    object_slot::ANIMATION.write(object, animation);
    // X comes from the add.w that doubled the frame byte, which never carries.
    cpu.x.set(false);
    cpu.flags_move(animation);

    cpu.charge(28 + 84 + 28 + 154 + 112);
    cpu.rts()
}
