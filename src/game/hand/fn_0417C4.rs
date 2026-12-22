use crate::prelude::*;

const RELEASED_STATE: u8 = 0x1C;
const STATUS_INTERACTING_BIT: u8 = 0x01;
const FACING_BIT: u8 = 0x01;
const MIRROR_BIT: u8 = 0x80;
const ONE_REPEAT: u8 = 1;

pub fn player_release_interaction(cpu: &Cpu) -> Next {
    cpu.sync(0x0417C4)?;

    let player = cpu.a[1].long();
    player_object_layout::INTERACTION_MODE.write(player, 0);
    GRAB_SEARCH_ACTIVE.write(0);
    player_object_layout::STATE.write(player, RELEASED_STATE);
    player_object_layout::STATUS.write(
        cpu.a[0].long(),
        player_object_layout::STATUS.read(cpu.a[0].long()) & !STATUS_INTERACTING_BIT,
    );
    ACTION_REPEAT_COUNT.write(ONE_REPEAT);
    object_slot::FACING.write(player, object_slot::FACING.read(player) & !FACING_BIT);
    let flags = object_slot::FLAGS.read(player);
    object_slot::FLAGS.write(player, flags ^ flags & MIRROR_BIT);

    cpu.flags_move(ONE_REPEAT);
    // Z is the bit test of the last bclr, made before the mirror bit is cleared.
    cpu.z.set(flags & MIRROR_BIT == 0);
    cpu.charge(70 + 112 + 140 + 112 + 140 + 140 + 140 + 140 + 112);
    cpu.rts()
}
