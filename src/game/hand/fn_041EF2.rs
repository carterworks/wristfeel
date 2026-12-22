use crate::prelude::*;

const REACH_MARGIN: u8 = 6;

fn absolute_gap(cpu: &Cpu, reach: u16, position: u16) -> u16 {
    let difference = reach.wrapping_sub(position);
    cpu.flags_sub(reach, position);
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

fn gap_beyond_reach(cpu: &Cpu, gap: u16, extent: u8) -> u16 {
    let reach = u16::from(REACH_MARGIN.wrapping_add(extent));
    cpu.flags_add(REACH_MARGIN, extent);
    cpu.d[3].set_long(u32::from(reach));
    let beyond = gap.wrapping_sub(reach);
    cpu.flags_sub(gap, reach);
    beyond
}

pub fn grab_target_in_reach(cpu: &Cpu) -> Next {
    cpu.sync(0x041EF2)?;

    let object = cpu.a[0].long();
    cpu.d[5].set_long(0);
    if GRAB_SEARCH_ACTIVE.read() == 0 {
        cpu.flags_move(0u32);
        cpu.charge(112 + 56 + 28 + 112);
        return cpu.rts();
    }
    cpu.d[1].set_long(sign_extended(SPAWN_SCREEN_X.read()));
    cpu.d[2].set_long(sign_extended(SPAWN_SCREEN_Y.read()));
    cpu.charge(112 + 70 + 28 + 28 + 28 + 168);
    let gap_x = absolute_gap(cpu, cpu.d[1].word(), level_object::X.read(object));
    cpu.d[1].set_word(gap_x);

    cpu.sync(0x041F12)?;
    let beyond_x = gap_beyond_reach(cpu, gap_x, object_size_bytes::SIZE_A_HIGH.read(object));
    cpu.d[1].set_word(beyond_x);
    cpu.charge(28 + 84 + 28);
    if beyond_x as i16 >= 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(84);

    let gap_y = absolute_gap(cpu, cpu.d[2].word(), level_object::Y.read(object));
    let beyond_y = gap_beyond_reach(cpu, gap_y, object_size_bytes::SIZE_A_LOW.read(object));
    cpu.d[2].set_word(beyond_y);
    cpu.charge(28 + 84 + 28);
    if beyond_y as i16 >= 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    cpu.d[5].set_long(1);
    cpu.flags_move(1u32);
    cpu.charge(56 + 28 + 112);
    cpu.rts()
}
