use crate::prelude::*;

fn absolute_gap(cpu: &Cpu, other: u16, own: u16) -> u16 {
    let difference = other.wrapping_sub(own);
    cpu.flags_sub(other, own);
    cpu.charge(84);
    if difference as i16 >= 0 {
        cpu.charge(70);
        return difference;
    }
    let negated = difference.wrapping_neg();
    cpu.flags_sub(0, difference);
    cpu.charge(56 + 28);
    negated
}

fn gap_beyond_extents(cpu: &Cpu, gap: u16, other_extent: u8, own_extent: u8) -> u16 {
    let extent = u16::from(other_extent.wrapping_add(own_extent));
    cpu.d[3].set_long(u32::from(extent));
    let beyond = gap.wrapping_sub(extent);
    cpu.flags_sub(gap, extent);
    beyond
}

pub fn object_size_boxes_overlap(cpu: &Cpu) -> Next {
    cpu.sync(0x041E24)?;

    let other = cpu.a[2].long();
    let own = cpu.a[0].long();
    cpu.d[5].set_long(0);
    let other_mapping = object_slot::MAPPING.read(other);
    if other_mapping == 0 {
        cpu.flags_move(0u8);
        cpu.charge(28 + 84 + 70 + 112);
        return cpu.rts();
    }
    cpu.d[2].set_word(level_object::Y.read(other));
    cpu.charge(28 + 84 + 84 + 84 + 84);
    let gap_x = absolute_gap(cpu, level_object::X.read(other), level_object::X.read(own));
    cpu.d[1].set_word(gap_x);

    cpu.sync(0x041E3E)?;
    let beyond_x = gap_beyond_extents(
        cpu,
        gap_x,
        object_size_bytes::SIZE_B_HIGH.read(other),
        object_size_bytes::SIZE_B_HIGH.read(own),
    );
    cpu.d[1].set_word(beyond_x);
    cpu.charge(28 + 84 + 84 + 28);
    if beyond_x as i16 >= 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(84);

    let gap_y = absolute_gap(cpu, cpu.d[2].word(), level_object::Y.read(own));
    let beyond_y = gap_beyond_extents(
        cpu,
        gap_y,
        object_size_bytes::SIZE_B_LOW.read(other),
        object_size_bytes::SIZE_B_LOW.read(own),
    );
    cpu.d[2].set_word(beyond_y);
    cpu.charge(28 + 84 + 84 + 28);
    if beyond_y as i16 >= 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    cpu.d[5].set_long(1);
    cpu.flags_move(1u32);
    cpu.charge(56 + 28 + 112);
    cpu.rts()
}
