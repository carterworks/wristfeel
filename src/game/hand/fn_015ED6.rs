use crate::prelude::*;

const FIRST_HOTSPOT_ANIMATION: u16 = 0x47;
const MIRROR_BIT: u8 = 0x80;

pub fn object_hotspot_update(cpu: &Cpu) -> Next {
    cpu.sync(0x015ED6)?;

    let object = cpu.a[0].long();
    cpu.a[1].set_long(OBJECT_HOTSPOT_TABLE);
    let animation = player_object_layout::ANIMATION_ID.read(object);
    let index = animation.wrapping_sub(FIRST_HOTSPOT_ANIMATION);
    let row_offset = u32::from(index.wrapping_add(index));
    cpu.d[0].set_long(row_offset);

    let row = OBJECT_HOTSPOT_TABLE.wrapping_add(short_address(row_offset));
    let mut dx = angle_offset_row::DX.read(row) as i8 as u16;
    let dy = angle_offset_row::DY.read(row) as i8 as u16;
    cpu.flags_move(dy);
    let flags = object_slot::FLAGS.read(object);
    cpu.z.set(flags & MIRROR_BIT == 0);
    // X is the carry out of add.w d0,d0, unless neg.w runs and leaves its own.
    cpu.x.set(index >> 15 != 0);
    cpu.charge(84 + 28 + 84 + 56 + 28 + 28 + 28 + 98 + 98 + 28 + 28 + 112);
    if flags & MIRROR_BIT != 0 {
        let mirrored = dx.wrapping_neg();
        cpu.flags_sub(0, dx);
        dx = mirrored;
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_long(u32::from(dx));
    cpu.d[2].set_long(u32::from(dy));

    cpu.sync(0x015F02)?;
    let x = level_object::X.read(object);
    let hotspot_x = dx.wrapping_add(x);
    let y = level_object::Y.read(object);
    let hotspot_y = dy.wrapping_add(y);
    cpu.d[1].set_long(u32::from(hotspot_x));
    cpu.d[2].set_long(u32::from(hotspot_y));
    // X is the carry out of the last add.w, the y one.
    cpu.x.set((u32::from(dy) + u32::from(y)) >> 16 != 0);
    OBJECT_HOTSPOT_X.write(hotspot_x);
    OBJECT_HOTSPOT_Y.write(hotspot_y);
    cpu.flags_move(hotspot_y);
    cpu.charge(84 + 84 + 112 + 112 + 112);
    cpu.rts()
}
