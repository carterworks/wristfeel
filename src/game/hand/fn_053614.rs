use crate::prelude::*;

const TARGET_COUNT: u16 = 4;
const POINTER_BYTES: u32 = 4;

fn distance_from(cpu: &Cpu, own: u16, other: u16) -> u16 {
    let distance = own.wrapping_sub(other);
    cpu.flags_sub(own, other);
    if (own as i16) < other as i16 {
        let negated = distance.wrapping_neg();
        cpu.flags_sub(0, distance);
        cpu.charge(56 + 28);
        return negated;
    }
    cpu.charge(70);
    distance
}

fn within(cpu: &Cpu, distance: u16, own_half: u8, other_half: u8) -> bool {
    let reach = own_half.wrapping_add(other_half);
    cpu.flags_add(own_half, other_half);
    cpu.d[3].set_long(u32::from(reach));
    cpu.flags_cmp(u16::from(reach), distance);
    i16::from(reach) >= distance as i16
}

pub fn routine_ec_mark_overlapping_targets(cpu: &Cpu) -> Next {
    cpu.sync(0x053614)?;
    cpu.d[0].set_long(0);
    cpu.flags_move(0u32);
    cpu.a[2].set_long(short_address(ROUTINE_EC_TARGET_OBJECTS));
    cpu.charge(28 + 56);
    loop {
        cpu.sync(0x05361A)?;
        let slot = cpu.a[2].long();
        let mut target = read_long(slot);
        cpu.a[1].set_long(target);
        cpu.a[2].set_long(slot.wrapping_add(POINTER_BYTES));
        let pointer = read_long(slot);
        cpu.flags_move(pointer);
        cpu.charge(84 + 112);
        if pointer != 0 {
            let object = cpu.a[0].long();
            let own_x = level_object::X.read(object);
            let own_y = level_object::Y.read(object);
            cpu.charge(56 + 84 + 84 + 84);
            let target_x = level_object::X.read(target);
            let distance_x = distance_from(cpu, own_x, target_x);
            cpu.d[1].set_word(distance_x);
            cpu.charge(84);
            let target_y = level_object::Y.read(target);
            let distance_y = distance_from(cpu, own_y, target_y);
            cpu.d[2].set_word(distance_y);
            cpu.sync(0x05363A)?;

            let object = cpu.a[0].long();
            target = cpu.a[1].long();
            let own_width = object_size_bytes::SIZE_B_HIGH.read(object);
            let target_width = object_size_bytes::SIZE_B_HIGH.read(target);
            cpu.charge(28 + 84 + 84 + 28);
            if !within(cpu, cpu.d[1].word(), own_width, target_width) {
                cpu.charge(70);
            } else {
                let own_height = object_size_bytes::SIZE_B_LOW.read(object);
                let target_height = object_size_bytes::SIZE_B_LOW.read(target);
                cpu.charge(56 + 28 + 84 + 84 + 28);
                if !within(cpu, cpu.d[2].word(), own_height, target_height) {
                    cpu.charge(70);
                } else {
                    let hit_bit: u8 = 1 << (cpu.d[0].long() & 7);
                    let hits = ROUTINE_EC_HIT_BITS.read();
                    cpu.z.set(hits & hit_bit == 0);
                    ROUTINE_EC_HIT_BITS.write(hits | hit_bit);
                    cpu.charge(56 + 112);
                }
            }
        } else {
            cpu.charge(70);
        }
        let counted = cpu.d[0].word().wrapping_add(1);
        cpu.flags_add(cpu.d[0].word(), 1);
        cpu.d[0].set_word(counted);
        cpu.flags_cmp(counted, TARGET_COUNT);
        cpu.charge(28 + 56);
        if counted as i16 >= TARGET_COUNT as i16 {
            cpu.charge(56 + 112);
            return cpu.rts();
        }
        cpu.charge(70);
    }
}
