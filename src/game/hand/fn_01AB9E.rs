use crate::prelude::*;

const LAST_BOUNCE_FRAME: u8 = 8;
const RESTING_SUBSTATE: u8 = 4;
const BOUNCE_VELOCITY_Y: u16 = 0xFD40;
const AIRBORNE_BIT: u8 = 0x02;
const LAUNCH_CLEAR_BIT: u8 = 0x02;
const BOUNCE_STATE: u8 = 0x0B;
const STATE_STARTED_BIT: u8 = 0x80;
const BOUNCE_ANIMATION: u16 = 2;

pub fn player_bounce_or_land_on_shared_y(cpu: &Cpu) -> Next {
    cpu.sync(0x01AB9E)?;

    let player = cpu.a[0].long();
    let shared_y = read_word(GAMEPLAY_SHARED_VALUE.address);
    let y = player_object_layout::Y.read(player);
    cpu.d[0].set_word(shared_y);
    cpu.flags_cmp(shared_y, y);
    if shared_y <= y {
        cpu.charge(84 + 84 + 56 + 112);
        return cpu.rts();
    }

    let frame_index = object_slot::FRAME_INDEX.read(player);
    cpu.flags_cmp(frame_index, LAST_BOUNCE_FRAME);
    if frame_index > LAST_BOUNCE_FRAME {
        player_object_layout::SUBSTATE.write(player, RESTING_SUBSTATE);
        player_object_layout::Y.write(player, shared_y);
        object_slot::VELOCITY_X.write(player, 0);
        object_slot::VELOCITY_Y.write(player, 0);
        cpu.flags_move(0u32);
        cpu.charge(84 + 84 + 70 + 112 + 56 + 112 + 84 + 168 + 112);
        return cpu.rts();
    }

    object_slot::VELOCITY_Y.write(player, BOUNCE_VELOCITY_Y);
    player_object_layout::LEVEL_FLAG.write(player, 0);
    cpu.flags_move(0u8);
    player_object_layout::MOTION_FLAGS.write(
        player,
        player_object_layout::MOTION_FLAGS.read(player) | AIRBORNE_BIT,
    );
    let launch_flags = player_object_layout::LAUNCH_FLAGS.read(player);
    player_object_layout::LAUNCH_FLAGS.write(player, launch_flags & !LAUNCH_CLEAR_BIT);
    cpu.z.set(launch_flags & LAUNCH_CLEAR_BIT == 0);
    cpu.charge(84 + 84 + 70 + 112 + 70 + 112 + 112 + 140 + 140);

    cpu.sync(0x01ABDC)?;
    player_object_layout::STATE.write(player, BOUNCE_STATE);
    player_object_layout::STATE.write(
        player,
        player_object_layout::STATE.read(player) | STATE_STARTED_BIT,
    );
    object_slot::FRAME_TIMER.write(player, 0);
    object_slot::ANIMATION.write(player, BOUNCE_ANIMATION);
    let next_frame = read_byte(
        PLAYER_BOUNCE_FRAME_INDEX_TABLE + u32::from(object_slot::FRAME_INDEX.read(player)),
    );
    cpu.d[0].set_long(u32::from(next_frame));
    object_slot::FRAME_INDEX.write(player, next_frame);
    cpu.flags_move(next_frame);
    cpu.charge(112 + 140 + 112 + 112 + 28 + 84 + 98 + 84 + 112);
    cpu.rts()
}
