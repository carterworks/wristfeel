use crate::prelude::*;

const MIRRORED_OCTANT_BIT: u16 = 0x40;
const OCTANT_SPAN: u16 = 0x40;

pub fn angle_from_octant_ratio(cpu: &Cpu) -> Next {
    cpu.sync(0x05451A)?;

    let octant = cpu.d[2].byte();
    let row_offset = u16::from(octant) * 2;
    let base_angle = read_word(OCTANT_BASE_ANGLE_TABLE + u32::from(row_offset));
    let mut within = u16::from(cpu.d[1].byte());
    cpu.charge(28 + 28 + 28 + 28 + 56 + 98 + 28 + 70);

    if base_angle & MIRRORED_OCTANT_BIT != 0 {
        within = OCTANT_SPAN.wrapping_sub(within);
        cpu.charge(56 + 28 + 56);
    } else {
        cpu.charge(70);
    }
    let angle = base_angle.wrapping_add(within);

    cpu.d[0].set_long(u32::from(angle));
    cpu.d[3].set_word(within);
    cpu.a[3].set_long(OCTANT_BASE_ANGLE_TABLE);
    cpu.flags_add(base_angle, within);
    cpu.charge(28 + 112);
    cpu.rts()
}
