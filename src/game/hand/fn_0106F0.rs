use crate::prelude::*;

const STATE_STEP: u8 = 4;
const LAUNCH_FRAME: u8 = 4;
const LAUNCH_VELOCITY_X: u16 = 0xF400;
const LAUNCH_Y_BELOW_X: u16 = 0x80;
const RELEASE_FRAME: u8 = 0;
const OWNER_RELEASED: u8 = 0xFF;

fn launch(cpu: &Cpu, object: u32) {
    object_slot::FRAME.write(object, LAUNCH_FRAME);
    object_slot::VELOCITY_X.write(object, LAUNCH_VELOCITY_X);
    object_slot::VELOCITY_Y.write(object, LAUNCH_VELOCITY_X.wrapping_neg());
    let x = level_object::X.read(object);
    let y = x.wrapping_add(LAUNCH_Y_BELOW_X);
    cpu.d[0].set_word(y);
    level_object::Y.write(object, y);
    cpu.flags_add(x, LAUNCH_Y_BELOW_X);
    cpu.flags_move(y);
    cpu.charge(112 + 56 + 84 + 28 + 84 + 84 + 56 + 84 + 112);
}

pub fn routine_668_launch_or_release(cpu: &Cpu) -> Next {
    cpu.sync(0x0106F0)?;

    let object = cpu.a[0].long();
    let state = level_object::STATE.read(object);
    let next_state = state.wrapping_add(STATE_STEP);
    level_object::STATE.write(object, next_state);
    cpu.flags_add(state, STATE_STEP);
    let owner = sign_extended(routine_668_object::OWNER.read(object));
    cpu.a[1].set_long(owner);
    let owner_substate = level_object::SUBSTATE.read(owner);
    cpu.flags_move(owner_substate);
    cpu.charge(70 + 112 + 84 + 84);
    if owner_substate != 0 {
        cpu.charge(70);
        launch(cpu, object);
        return cpu.rts();
    }
    cpu.charge(56);

    cpu.sync(0x0107F8)?;

    let chance = random_value_layout::LOW_BYTE.read(RANDOM_VALUE.address);
    if chance as i8 >= 0 {
        cpu.charge(84 + 56);
        launch(cpu, object);
        return cpu.rts();
    }
    object_slot::FRAME.write(object, RELEASE_FRAME);
    let velocity = object_slot::VELOCITY_X.read(object);
    let halved = (velocity as i16 >> 1) as u16;
    cpu.d[0].set_word(halved);
    object_slot::VELOCITY_X.write(object, halved);
    level_object::SUBSTATE.write(owner, OWNER_RELEASED);
    // X keeps the bit the asr.w shifted out: the moves after it leave X alone.
    cpu.x.set(velocity & 1 != 0);
    cpu.flags_move(OWNER_RELEASED);
    cpu.charge(84 + 70 + 112 + 84 + 56 + 84 + 112 + 112);
    cpu.rts()
}
