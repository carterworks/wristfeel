use crate::prelude::*;

const START_BUTTON: u8 = 0x80;
const FLAG_SET: u8 = 0xFF;

pub fn level_scene_object_flag_on_start(cpu: &Cpu) -> Next {
    cpu.sync(0x06076A)?;

    let newly_pressed = pad_state_bytes::NEWLY_PRESSED.read(PAD1_STATE.address);
    if newly_pressed & START_BUTTON == 0 {
        // btst only changes Z; N, V and C keep their values from before the call.
        cpu.z.set(true);
        cpu.charge(70 + 112 + 70 + 112);
    } else {
        object_pair_position_layout::FLAG.write(OBJECT_PAIR_POSITION.address, FLAG_SET);
        cpu.flags_move(FLAG_SET);
        cpu.charge(70 + 112 + 56 + 112 + 112);
    }
    cpu.rts()
}
