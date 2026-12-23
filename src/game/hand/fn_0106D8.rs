use crate::prelude::*;

const STATE_STEP: u8 = 4;
const NEXT_FRAME: u8 = 1;
const MIRROR_BIT: u8 = 0x80;

pub fn object_advance_state_doubling_velocity_x_random_mirror(cpu: &Cpu) -> Next {
    cpu.sync(0x0106D8)?;

    let object = cpu.a[0].long();
    let state = read_byte(object_slot::STATE.of(object));
    write_byte(
        object_slot::STATE.of(object),
        state.wrapping_add(STATE_STEP),
    );
    object_slot::FRAME.write(object, NEXT_FRAME);

    let velocity = object_slot::VELOCITY_X.read(object);
    let doubled = velocity << 1;
    cpu.d[0].set_word(doubled);
    object_slot::VELOCITY_X.write(object, doubled);
    // X keeps the bit asl.w shifted out; the tests after it leave X alone.
    cpu.x.set(velocity >> 15 != 0);

    let random_byte = random_value_layout::LOW_WORD_HIGH_BYTE.read(RANDOM_VALUE.address);
    cpu.flags_move(random_byte);
    if random_byte & 0x80 != 0 {
        cpu.charge(70 + 112 + 112 + 84 + 56 + 84 + 84 + 70 + 112);
        return cpu.rts();
    }

    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags | MIRROR_BIT);
    cpu.z.set(flags & MIRROR_BIT == 0);
    cpu.charge(70 + 112 + 112 + 84 + 56 + 84 + 84 + 56 + 140 + 112);
    cpu.rts()
}
