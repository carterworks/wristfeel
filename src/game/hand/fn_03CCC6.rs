use crate::prelude::*;

const OFFSET_X: u16 = 0x0C;
const OFFSET_Y: u16 = 0x14;

pub fn level_object_place_at_pair_position(cpu: &Cpu) -> Next {
    cpu.sync(0x03CCC6)?;

    let object = cpu.a[0].long();
    let pair_x = position_words_layout::X.read(OBJECT_PAIR_POSITION.address);
    let x = pair_x.wrapping_sub(OFFSET_X);
    level_object::X.write(object, x);
    let pair_y = position_words_layout::Y.read(OBJECT_PAIR_POSITION.address);
    let y = pair_y.wrapping_sub(OFFSET_Y);
    level_object::Y.write(object, y);

    cpu.d[0].set_word(y);
    cpu.flags_move(y);
    // X keeps the borrow of the y offset: the store after it leaves X alone.
    cpu.x.set(pair_y < OFFSET_Y);

    cpu.charge(84 + 56 + 84 + 84 + 56 + 84 + 112);
    cpu.rts()
}
