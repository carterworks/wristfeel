use crate::prelude::*;

const FACING_BIT: u8 = 0x01;
const PREFERRED_TILE_ATTRIBUTES: u16 = 2;

fn prefer_other_attributes(cpu: &Cpu, other_hit: u32) {
    let other_attributes = terrain_probe_hit::TILE_ATTRIBUTES.read(other_hit);
    cpu.flags_cmp(other_attributes, PREFERRED_TILE_ATTRIBUTES);
    if other_attributes != PREFERRED_TILE_ATTRIBUTES {
        cpu.charge(112 + 70);
        return;
    }
    cpu.d[5].set_word(other_attributes);
    cpu.flags_move(other_attributes);
    cpu.charge(112 + 56 + 84);
}

pub fn terrain_probe_pick_nearer_hit(cpu: &Cpu) -> Next {
    cpu.sync(0x01FDE8)?;

    let first_hit = TERRAIN_PROBE_FIRST_HIT.address;
    let second_hit = TERRAIN_PROBE_SECOND_HIT.address;
    cpu.d[0].set_byte(terrain_probe_hit::TERRAIN_CLASS.read(second_hit));
    cpu.d[5].set_word(terrain_probe_hit::TILE_ATTRIBUTES.read(second_hit));
    let second_distance = cpu.d[3].word();
    let first_distance = cpu.d[4].word();
    cpu.flags_cmp(second_distance, first_distance);
    cpu.charge(84 + 84 + 28);
    let take_first;
    if second_distance == first_distance {
        let facing = object_slot::FACING.read(cpu.a[0].long());
        cpu.z.set(facing & FACING_BIT == 0);
        take_first = facing & FACING_BIT != 0;
        cpu.charge(70 + 112);
        if take_first {
            cpu.charge(56 + 70);
        } else {
            cpu.charge(70);
        }
    } else if (second_distance as i16) < first_distance as i16 {
        cpu.charge(56 + 70);
        take_first = false;
    } else {
        cpu.charge(56 + 56);
        take_first = true;
    }

    if take_first {
        cpu.d[6].set_long(0);
        cpu.d[3].set_word(first_distance);
        cpu.d[0].set_byte(terrain_probe_hit::TERRAIN_CLASS.read(first_hit));
        cpu.d[5].set_word(terrain_probe_hit::TILE_ATTRIBUTES.read(first_hit));
        cpu.charge(28 + 28 + 84 + 84);
        prefer_other_attributes(cpu, second_hit);
    } else {
        cpu.d[6].set_long(1);
        cpu.charge(28);
        prefer_other_attributes(cpu, first_hit);
    }
    cpu.charge(112);
    cpu.rts()
}
