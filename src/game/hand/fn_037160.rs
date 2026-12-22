use crate::prelude::*;

const TRIGGER_CONTROL_MODE: u8 = 4;
const DROP_STATE: u8 = 0x14;
const DROP_FRAME: u8 = 9;
const DROP_VELOCITY_Y: u16 = 0xC0;
const OFFSET_FROM_ANCHOR_X: u16 = 0x14;
const START_Y: u16 = 0xFFC0;

pub fn object_drop_in_on_player_control_mode(cpu: &Cpu) -> Next {
    cpu.sync(0x037160)?;

    let mode = PLAYER_CONTROL_MODE.read();
    cpu.flags_cmp(mode, TRIGGER_CONTROL_MODE);
    if mode != TRIGGER_CONTROL_MODE {
        cpu.charge(70 + 112 + 56 + 112);
        return cpu.rts();
    }
    cpu.charge(70 + 112 + 70);

    cpu.sync(0x037278)?;
    let object = cpu.a[0].long();
    level_object::STATE.write(object, DROP_STATE);
    object_slot::FRAME.write(object, DROP_FRAME);
    object_slot::VELOCITY_X.write(object, 0);
    object_slot::VELOCITY_Y.write(object, DROP_VELOCITY_Y);
    let anchor_x = level_object::X.read(cpu.a[5].long());
    level_object::X.write(object, anchor_x);
    let x = anchor_x.wrapping_add(OFFSET_FROM_ANCHOR_X);
    level_object::X.write(object, x);
    cpu.flags_add(anchor_x, OFFSET_FROM_ANCHOR_X);
    level_object::Y.write(object, START_Y);
    cpu.flags_move(START_Y);
    cpu.charge(112 + 112 + 168 + 140 + 140 + 112 + 112);
    cpu.rts()
}
