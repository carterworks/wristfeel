use crate::prelude::*;

const ANGLE_ROUNDING: u8 = 0x10;
const ANGLE_TO_DIRECTION_SHIFT: u8 = 5;
const AIRBORNE_BIT: u8 = 0x02;
const MIRROR_BIT: u8 = 0x80;
const FACING_BIT: u8 = 0x01;

fn set_bit(cpu: &Cpu, address: u32, mask: u8) {
    let old = read_byte(address);
    write_byte(address, old | mask);
    cpu.z.set(old & mask == 0);
}

fn clear_bit(cpu: &Cpu, address: u32, mask: u8) {
    let old = read_byte(address);
    write_byte(address, old & !mask);
    cpu.z.set(old & mask == 0);
}

pub fn player_set_animation_by_move_angle(cpu: &Cpu) -> Next {
    cpu.sync(0x015926)?;

    let player = cpu.a[0].long();
    let rounded_angle = player_object_layout::MOVE_ANGLE
        .read(player)
        .wrapping_add(ANGLE_ROUNDING);
    let direction = u16::from(rounded_angle >> ANGLE_TO_DIRECTION_SHIFT);
    let entry_offset = u32::from(direction + direction);
    cpu.d[0].set_long(entry_offset);
    cpu.flags_add(direction, direction);
    let motion_flags = player_object_layout::MOTION_FLAGS.read(player);
    cpu.z.set(motion_flags & AIRBORNE_BIT == 0);
    cpu.charge(28 + 84 + 56 + 112 + 28 + 84 + 112);
    if motion_flags & AIRBORNE_BIT != 0 {
        cpu.a[1].set_long(PLAYER_AIR_ANIMATION_BY_MOVE_ANGLE_TABLE);
        cpu.charge(56 + 84);
    } else {
        cpu.a[1].set_long(PLAYER_ANIMATION_BY_MOVE_ANGLE_TABLE);
        cpu.charge(70);
    }

    cpu.sync(0x015948)?;

    let mut pair_cursor = cpu.a[1].long().wrapping_add(entry_offset);
    let animation = read_byte(pair_cursor);
    player_object_layout::ANIMATION_ID.write(player, u16::from(animation));
    pair_cursor = pair_cursor.wrapping_add(1);
    let facing = read_byte(pair_cursor);
    cpu.d[1].set_long(u32::from(facing));
    cpu.flags_move(facing);
    cpu.charge(28 + 98 + 84 + 98);
    if facing == 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    if (facing as i8) < 0 {
        set_bit(cpu, object_slot::FLAGS.of(player), MIRROR_BIT);
        set_bit(
            cpu,
            player_object_layout::MOTION_FLAGS.of(player),
            FACING_BIT,
        );
        cpu.charge(84 + 70 + 140 + 140 + 112);
    } else {
        clear_bit(cpu, object_slot::FLAGS.of(player), MIRROR_BIT);
        clear_bit(
            cpu,
            player_object_layout::MOTION_FLAGS.of(player),
            FACING_BIT,
        );
        cpu.charge(84 + 56 + 140 + 140 + 70 + 112);
    }
    cpu.rts()
}
