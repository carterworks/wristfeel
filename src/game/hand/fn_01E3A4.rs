use crate::prelude::*;

const WATCHED_BUTTON_BIT: u8 = 0x10;
const ENTERED_STATE: u8 = 0x18;

pub fn level_object_enter_state_18_on_press_bit4(cpu: &Cpu) -> Next {
    cpu.sync(0x01E3A4)?;

    let newly_pressed = pad_state_bytes::NEWLY_PRESSED.read(PAD1_STATE.address);
    let pressed = newly_pressed & WATCHED_BUTTON_BIT != 0;
    cpu.z.set(!pressed);
    if pressed {
        level_object::STATE.write(cpu.a[0].long(), ENTERED_STATE);
        cpu.flags_move(ENTERED_STATE);
        cpu.charge(112 + 70 + 112 + 112);
    } else {
        cpu.charge(112 + 56 + 112);
    }
    cpu.rts()
}
