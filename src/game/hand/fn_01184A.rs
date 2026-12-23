use crate::prelude::*;

const X_CHOICE_OFFSET_MASK: u16 = 6;

pub fn scene_3_object_random_x(cpu: &Cpu) -> Next {
    cpu.sync(0x01184A)?;

    let object = sign_extended(SCENE_3_REPOSITIONED_OBJECT.read());
    let random_high_word = read_word(RANDOM_VALUE.address);
    let choice_offset = random_high_word & X_CHOICE_OFFSET_MASK;
    let x = read_word(SCENE_3_OBJECT_X_TABLE + u32::from(choice_offset));
    write_word(object_slot::POSITION_X.of(object), x);

    cpu.a[1].set_long(object);
    cpu.d[0].set_word(choice_offset);
    cpu.flags_move(x);
    cpu.charge(84 + 84 + 56 + 154 + 112);
    cpu.rts()
}
