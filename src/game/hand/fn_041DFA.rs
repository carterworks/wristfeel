use crate::prelude::*;

fn distance(cpu: &Cpu, point: u16, centre: u16) -> u16 {
    let difference = point.wrapping_sub(centre);
    cpu.flags_sub(point, centre);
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

fn within(cpu: &Cpu, gap: u16, extent: u8) -> bool {
    cpu.d[3].set_long(u32::from(extent));
    cpu.flags_cmp(gap, u16::from(extent));
    cpu.charge(28 + 84 + 28);
    gap <= u16::from(extent)
}

pub fn point_inside_object_size_box(cpu: &Cpu) -> Next {
    cpu.sync(0x041DFA)?;

    cpu.d[5].set_long(0);
    cpu.charge(28);
    let gap_x = distance(cpu, cpu.d[1].word(), level_object::X.read(cpu.a[0].long()));
    cpu.d[1].set_word(gap_x);
    if !within(
        cpu,
        gap_x,
        object_size_bytes::SIZE_B_HIGH.read(cpu.a[0].long()),
    ) {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(56);

    let gap_y = distance(cpu, cpu.d[2].word(), level_object::Y.read(cpu.a[0].long()));
    cpu.d[2].set_word(gap_y);
    if !within(
        cpu,
        gap_y,
        object_size_bytes::SIZE_B_LOW.read(cpu.a[0].long()),
    ) {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    cpu.d[5].set_long(1);
    cpu.flags_move(1u32);
    cpu.charge(56 + 28 + 112);
    cpu.rts()
}
