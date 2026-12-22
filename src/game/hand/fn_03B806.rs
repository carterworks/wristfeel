use crate::prelude::*;

const MIRROR_BIT: u8 = 0x80;

pub fn linked_part_apply_frame_offset(cpu: &Cpu) -> Next {
    cpu.sync(0x03B806)?;

    let row_offset = u32::from(object_slot::FRAME.read(cpu.a[0].long())) * FRAME_OFFSET_ROW_SIZE;
    let row = LINKED_PART_FRAME_OFFSET_TABLE + row_offset;
    cpu.a[2].set_long(row);

    let mut dx = frame_offset_row::DX.read(row);
    cpu.charge(28 + 84 + 42 + 28 + 84 + 84 + 112);
    if object_slot::FLAGS.read(cpu.a[0].long()) & MIRROR_BIT != 0 {
        dx = dx.wrapping_neg();
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }

    let x = level_object::X.read(cpu.a[0].long());
    level_object::X.write(cpu.a[0].long(), x.wrapping_add(dx));

    let dy = frame_offset_row::DY.read(row);
    cpu.d[0].set_long(u32::from(dy));
    let y = level_object::Y.read(cpu.a[0].long());
    let new_y = y.wrapping_add(dy);
    level_object::Y.write(cpu.a[0].long(), new_y);
    cpu.flags_add(y, dy);

    cpu.charge(112 + 84 + 112 + 112);
    cpu.rts()
}
