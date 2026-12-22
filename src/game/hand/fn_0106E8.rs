use crate::prelude::*;

const STATE_STEP: u8 = 4;
const NEXT_FRAME: u8 = 3;

pub fn object_advance_state_halving_velocity_x(cpu: &Cpu) -> Next {
    cpu.sync(0x0106E8)?;

    let object = cpu.a[0].long();
    level_object::STATE.write(
        object,
        level_object::STATE.read(object).wrapping_add(STATE_STEP),
    );
    object_slot::FRAME.write(object, NEXT_FRAME);

    let velocity = object_slot::VELOCITY_X.read(object);
    let halved = (velocity as i16 >> 1) as u16;
    object_slot::VELOCITY_X.write(object, halved);

    cpu.d[0].set_word(halved);
    cpu.flags_move(halved);
    // X keeps the bit the halving shifted out: the store after it leaves X alone.
    cpu.x.set(velocity & 1 != 0);

    cpu.charge(70 + 112 + 112 + 84 + 42 + 14 + 84 + 112);
    cpu.rts()
}
