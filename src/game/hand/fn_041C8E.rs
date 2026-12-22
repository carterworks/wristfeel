use crate::prelude::*;

const RESPONSE_BIT_2: u8 = 0x04;
const HURT_TERRAIN: u8 = 3;
const LEVEL_FLAG_BIT_0: u8 = 0x01;
const HURT_STATE: u8 = 0x14;
const HURT_SUBSTATE: u8 = 0x0B;

pub fn player_hurt_by_object(cpu: &Cpu) -> Next {
    cpu.sync(0x041C8E)?;

    let player = cpu.a[1].long();
    let health = player_object_layout::HEALTH.read(player);
    let lowered = health.wrapping_sub(1);
    player_object_layout::HEALTH.write(player, lowered);
    cpu.flags_sub(health, 1);
    GRAB_SEARCH_ACTIVE.write(0);
    object_slot::NEXT.write(player, cpu.a[0].word());
    player_object_layout::TERRAIN_RESPONSE_BITS.write(
        player,
        player_object_layout::TERRAIN_RESPONSE_BITS.read(player) & !RESPONSE_BIT_2,
    );
    player_object_layout::TERRAIN.write(player, HURT_TERRAIN);
    cpu.charge(112 + 140 + 84 + 140 + 112 + 112);
    if player_object_layout::LEVEL_FLAG.read(player) & LEVEL_FLAG_BIT_0 != 0 {
        player_object_layout::SUBSTATE.write(player, HURT_SUBSTATE);
        cpu.flags_move(HURT_SUBSTATE);
        cpu.charge(70 + 112 + 112);
    } else {
        player_object_layout::STATE.write(player, HURT_STATE);
        cpu.flags_move(HURT_STATE);
        cpu.charge(56 + 112 + 112);
    }
    cpu.rts()
}
