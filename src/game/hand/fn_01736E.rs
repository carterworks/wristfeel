use crate::prelude::*;

const PAD_B: u8 = 0x10;

pub fn player_check_b_press(cpu: &Cpu) -> Next {
    cpu.sync(0x01736E)?;

    let pressed = pad_state_bytes::NEWLY_PRESSED.read(PAD1_STATE.address);
    // btst leaves N, V and C alone and sets Z from the tested bit.
    cpu.z.set(pressed & PAD_B == 0);
    if pressed & PAD_B != 0 {
        cpu.charge(112 + 70);
        return cpu.jump(PLAYER_B_PRESS_ACTION, 0x017374);
    }
    cpu.charge(112 + 84 + 112);
    cpu.rts()
}
