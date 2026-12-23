use crate::prelude::*;

const LATCH_BIT: u8 = 0x01;
const HURT_STATE: u8 = 0x14;
const HURT_TERRAIN: u8 = 3;
const HURT_RESPONSE_BIT: u8 = 0x04;

pub fn player_hurt_once_per_latch(cpu: &Cpu) -> Next {
    cpu.sync(0x01641C)?;

    let latch = PLAYER_DEATH_LATCH.read();
    PLAYER_DEATH_LATCH.write(latch | LATCH_BIT);
    if latch & LATCH_BIT != 0 {
        cpu.z.set(false);
        cpu.charge(70 + 168 + 70 + 112);
        return cpu.rts();
    }

    let player = cpu.a[0].long();
    let health = player_object_layout::HEALTH.read(player);
    let remaining = health.wrapping_sub(1);
    player_object_layout::HEALTH.write(player, remaining);
    cpu.flags_sub(health, 1);
    player_object_layout::STATE.write(player, HURT_STATE);
    player_object_layout::TERRAIN.write(player, HURT_TERRAIN);
    cpu.flags_move(HURT_TERRAIN);
    let response = player_object_layout::TERRAIN_RESPONSE_BITS.read(player);
    player_object_layout::TERRAIN_RESPONSE_BITS.write(player, response | HURT_RESPONSE_BIT);
    cpu.z.set(response & HURT_RESPONSE_BIT == 0);

    cpu.charge(70 + 168 + 56 + 112 + 112 + 112 + 140 + 112);
    cpu.rts()
}
