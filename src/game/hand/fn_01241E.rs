use crate::prelude::*;

const STATE_MASK: u8 = 0x7F;
const STATE_DYING: u8 = 0x14;
const KILL_MARGIN: u16 = 0x14;
const DEATH_LATCH_BIT: u8 = 0x01;
const DYING_ACTION: u8 = 0x0C;
const DYING_TERRAIN: u8 = 3;

pub fn player_kill_below_kill_line(cpu: &Cpu) -> Next {
    cpu.sync(0x01241E)?;

    let state = player_object_layout::STATE.read(PLAYER_OBJECT) & STATE_MASK;
    cpu.d[0].set_word(u16::from(state));
    cpu.flags_cmp(state, STATE_DYING);
    if state == STATE_DYING {
        cpu.charge(84 + 56 + 56 + 70 + 112);
        return cpu.rts();
    }

    let player = short_address(PLAYER_OBJECT);
    cpu.a[1].set_long(player);
    let line = KILL_LINE_Y.read();
    let threshold = line.wrapping_sub(KILL_MARGIN);
    cpu.x.set(line < KILL_MARGIN);
    cpu.d[0].set_word(threshold);
    let player_y = player_object_layout::Y.read(player);
    cpu.flags_cmp(threshold, player_y);
    cpu.charge(84 + 56 + 56 + 56 + 56 + 84 + 56 + 84);
    if threshold as i16 > player_y as i16 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(56);

    cpu.sync(0x01243E)?;
    let latch = PLAYER_DEATH_LATCH.read();
    cpu.z.set(latch & DEATH_LATCH_BIT == 0);
    PLAYER_DEATH_LATCH.write(latch | DEATH_LATCH_BIT);
    if latch & DEATH_LATCH_BIT != 0 {
        cpu.charge(168 + 70 + 112);
        return cpu.rts();
    }

    player_object_layout::STATE.write(player, STATE_DYING);
    OBJECT_NEXT_ACTION.write(DYING_ACTION);
    let health = player_object_layout::HEALTH.read(player);
    player_object_layout::HEALTH.write(player, health.wrapping_sub(1));
    cpu.flags_sub(health, 1);
    player_object_layout::TERRAIN.write(player, DYING_TERRAIN);
    HUD_WRITE_ONLY_FLAG.write(1);
    cpu.flags_move(1u8);
    cpu.charge(168 + 56 + 112 + 140 + 112 + 112 + 112 + 112);
    cpu.rts()
}
