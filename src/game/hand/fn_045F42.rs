use crate::prelude::*;

pub fn scene_3_clear_moving_y_if_none_spawned(cpu: &Cpu) -> Next {
    cpu.sync(0x045F42)?;

    let spawned = SCENE_3_SPAWNED_FLAGS.read();
    if spawned != 0 {
        cpu.flags_move(spawned);
        cpu.charge(70 + 112 + 70 + 112);
    } else {
        // Only the integer word: the fraction of the 16.16 value is kept.
        write_word(SCENE_3_MOVING_Y_FIXED.address, 0);
        cpu.flags_move(0u16);
        cpu.charge(70 + 112 + 56 + 112 + 112);
    }
    cpu.rts()
}
