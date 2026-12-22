use crate::prelude::*;

const SECTOR_SHIFT: u8 = 5;

pub fn object_hotspot_from_angle(cpu: &Cpu) -> Next {
    cpu.sync(0x01A886)?;

    let object = cpu.a[0].long();
    cpu.a[2].set_long(ANGLE_HOTSPOT_OFFSET_TABLE);
    let angle = rotating_object::ANGLE.read(object);
    let row_offset = u32::from((angle >> SECTOR_SHIFT) * 2);
    cpu.d[0].set_long(row_offset);

    let row = ANGLE_HOTSPOT_OFFSET_TABLE + row_offset;
    let dx = angle_offset_row::DX.read(row) as i8 as u16;
    let dy = angle_offset_row::DY.read(row) as i8 as u16;
    let x = level_object::X.read(object);
    let hotspot_x = dx.wrapping_add(x);
    let y = level_object::Y.read(object);
    let hotspot_y = dy.wrapping_add(y);
    cpu.d[1].set_word(hotspot_x);
    cpu.d[2].set_word(hotspot_y);
    // X is the carry out of the last add.w, the y one.
    cpu.x.set((u32::from(dy) + u32::from(y)) >> 16 != 0);

    OBJECT_HOTSPOT_X.write(hotspot_x);
    OBJECT_HOTSPOT_Y.write(hotspot_y);
    cpu.flags_move(hotspot_y);
    cpu.charge(84 + 28 + 84 + 112 + 28 + 98 + 98 + 28 + 28 + 84 + 84 + 112 + 112 + 112);
    cpu.rts()
}
