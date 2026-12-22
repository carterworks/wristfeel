use crate::prelude::*;

const NEAR_DISTANCE: u16 = 0x50;
const NEAR_STATE: u8 = 0x0A;

pub fn level_object_set_state_a_within_50_of_a1(cpu: &Cpu) -> Next {
    cpu.sync(0x03D77C)?;

    let own_x = level_object::X.read(cpu.a[0].long());
    let other_x = level_object::X.read(cpu.a[1].long());
    let distance = own_x.wrapping_sub(other_x);
    cpu.d[5].set_word(distance);

    if distance as i16 > NEAR_DISTANCE as i16 {
        cpu.flags_cmp(distance, NEAR_DISTANCE);
        cpu.charge(84 + 84 + 56 + 70 + 112);
    } else {
        level_object::STATE.write(cpu.a[0].long(), NEAR_STATE);
        // The new return address makes the rts publish the position instead of returning to the
        // caller.
        write_long(cpu.a[7].long(), OBJECT_PAIR_POSITION_PUBLISH);
        cpu.flags_move(OBJECT_PAIR_POSITION_PUBLISH);
        cpu.charge(84 + 84 + 56 + 56 + 112 + 140 + 112);
    }
    // X keeps the borrow of the subtraction: the compare and the stores leave X alone.
    cpu.x.set(own_x < other_x);
    cpu.rts()
}
