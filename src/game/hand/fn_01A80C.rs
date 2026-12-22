use crate::prelude::*;

const HALF_DIRECTION: u8 = 0x10;
const DIRECTION_SHIFT: u8 = 5;
const ROW_BYTES: u32 = 4;
const KEEP_FACING: u8 = 2;
const FLIPPED_BIT: u8 = 0x80;
const UPSIDE_DOWN_BIT: u8 = 0x40;
const FACING_LEFT_BIT: u8 = 0x01;

pub fn player_pose_from_move_angle(cpu: &Cpu) -> Next {
    cpu.sync(0x01A80C)?;

    let player = cpu.a[0].long();
    cpu.a[1].set_long(PLAYER_MOVE_ANGLE_POSE_TABLE);
    let angle = player_object_layout::MOVE_ANGLE
        .read(player)
        .wrapping_add(HALF_DIRECTION);
    let row_offset = u32::from(angle >> DIRECTION_SHIFT) * ROW_BYTES;
    cpu.d[0].set_long(row_offset);
    cpu.x.set(false);
    let row = cpu.a[1].long().wrapping_add(row_offset);
    let animation_id = move_angle_pose_row::ANIMATION_ID.read(row);
    player_object_layout::ANIMATION_ID.write(player, u16::from(animation_id));
    let facing = move_angle_pose_row::FACING.read(row);
    cpu.d[1].set_long(u32::from(facing));
    cpu.flags_cmp(facing, KEEP_FACING);
    cpu.charge(84 + 28 + 84 + 56 + 112 + 28 + 28 + 28 + 98 + 84 + 98 + 56);
    if facing == KEEP_FACING {
        cpu.charge(70);
    } else {
        cpu.charge(56);

        cpu.sync(0x01A836)?;
        object_slot::FLAGS.write(player, object_slot::FLAGS.read(player) & !FLIPPED_BIT);
        player_object_layout::MOTION_FLAGS.write(
            player,
            player_object_layout::MOTION_FLAGS.read(player) & !FACING_LEFT_BIT,
        );
        cpu.flags_move(facing);
        cpu.charge(140 + 140 + 28);
        if facing == 0 {
            cpu.charge(70);
        } else {
            object_slot::FLAGS.write(player, object_slot::FLAGS.read(player) | FLIPPED_BIT);
            player_object_layout::MOTION_FLAGS.write(
                player,
                player_object_layout::MOTION_FLAGS.read(player) | FACING_LEFT_BIT,
            );
            cpu.z.set(true);
            cpu.charge(56 + 140 + 140);
        }
    }

    cpu.sync(0x01A852)?;
    let flags = object_slot::FLAGS.read(player);
    object_slot::FLAGS.write(player, flags & !UPSIDE_DOWN_BIT);
    let upside_down =
        move_angle_pose_row::UPSIDE_DOWN.read(cpu.a[1].long().wrapping_add(cpu.d[0].long()));
    cpu.d[1].set_byte(upside_down);
    cpu.flags_move(upside_down);
    if upside_down == 0 {
        cpu.charge(140 + 98 + 70 + 112);
        return cpu.rts();
    }
    object_slot::FLAGS.write(player, object_slot::FLAGS.read(player) | UPSIDE_DOWN_BIT);
    cpu.z.set(true);
    cpu.charge(140 + 98 + 56 + 140 + 112);
    cpu.rts()
}
