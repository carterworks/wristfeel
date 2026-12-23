use crate::prelude::*;

fn distance_between(cpu: &Cpu, other: u16, own: u16) -> u16 {
    let distance = other.wrapping_sub(own);
    cpu.flags_sub(other, own);
    if (other as i16) < own as i16 {
        let negated = distance.wrapping_neg();
        cpu.flags_sub(0, distance);
        cpu.charge(56 + 28);
        return negated;
    }
    cpu.charge(70);
    distance
}

fn beyond_reach(cpu: &Cpu, distance: u16, own_half: u8, other_half: u8) -> bool {
    let reach = own_half.wrapping_add(other_half);
    cpu.flags_add(own_half, other_half);
    cpu.d[1].set_long(u32::from(reach));
    cpu.flags_cmp(distance, u16::from(reach));
    distance as i16 > i16::from(reach)
}

pub fn routine_448_clear_contact_on_11c_overlap(cpu: &Cpu) -> Next {
    cpu.sync(0x031252)?;
    let object = cpu.a[0].long();
    let slot = u16::from(level_object::SUBSTATE.read(object));
    let slot_offset = u32::from(slot + slot);
    cpu.flags_add(slot, slot);
    cpu.d[0].set_long(slot_offset);
    let pointer_entry = short_address(ROUTINE_11C_OBJECT_POINTERS).wrapping_add(slot_offset);
    let other = sign_extended(read_word(pointer_entry));
    cpu.a[1].set_long(other);
    let other_routine = object_slot::ROUTINE.read(other);
    cpu.flags_move(other_routine);
    cpu.charge(28 + 84 + 28 + 56 + 98 + 56);
    if other_routine == 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(56 + 84 + 84);
    let other_x = level_object::X.read(other);
    let own_x = level_object::X.read(object);
    let distance_x = distance_between(cpu, other_x, own_x);
    cpu.d[0].set_word(distance_x);
    let own_half_width = object_size_bytes::SIZE_B_HIGH.read(object);
    let other_half_width = object_size_bytes::SIZE_B_HIGH.read(other);
    let apart = beyond_reach(cpu, distance_x, own_half_width, other_half_width);
    cpu.charge(28 + 84 + 84 + 28);
    if apart {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(56);
    cpu.sync(0x031280)?;

    let object = cpu.a[0].long();
    let other = cpu.a[1].long();
    cpu.charge(84 + 84);
    let other_y = level_object::Y.read(other);
    let own_y = level_object::Y.read(object);
    let distance_y = distance_between(cpu, other_y, own_y);
    cpu.d[0].set_word(distance_y);
    let own_half_height = object_size_bytes::SIZE_B_LOW.read(object);
    let other_half_height = object_size_bytes::SIZE_B_LOW.read(other);
    let apart = beyond_reach(cpu, distance_y, own_half_height, other_half_height);
    cpu.charge(28 + 84 + 84 + 28);
    if apart {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    level_object::CONTACT_COUNTDOWN.write(other, 0);
    level_object::CONTACT_COUNTDOWN.write(object, 0);
    cpu.flags_move(0u8);
    cpu.charge(56 + 112 + 112 + 112);
    cpu.rts()
}
