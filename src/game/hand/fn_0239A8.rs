use crate::prelude::*;

const JUMP_VELOCITY_Y: u16 = 0xF800;
const SPEED_INDEX_MASK: u8 = 0x07;

pub fn object_jump_toward_player_random_speed(cpu: &Cpu) -> Next {
    cpu.sync(0x0239A8)?;

    let object = cpu.a[0].long();
    object_slot::VELOCITY_Y.write(object, JUMP_VELOCITY_Y);
    let player = short_address(PLAYER_OBJECT);
    cpu.a[1].set_long(player);
    let offset = player_object_layout::X
        .read(player)
        .wrapping_sub(level_object::X.read(object));
    let scaled_offset = offset << 2;

    let speed_index =
        random_value_layout::HIGH_WORD_LOW_BYTE.read(RANDOM_VALUE.address) & SPEED_INDEX_MASK;
    let mut speed =
        read_word(JUMP_TOWARD_PLAYER_SPEED_TABLE + u32::from(speed_index + speed_index));
    cpu.charge(112 + 56 + 84 + 84 + 70 + 84 + 56 + 28 + 98 + 28);
    if (scaled_offset as i16) < 0 {
        speed = speed.wrapping_neg();
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }

    let sum = scaled_offset.wrapping_add(speed);
    cpu.d[0].set_word(sum);
    cpu.d[1].set_word(speed);
    // X is the carry out of the final add.w d1,d0.
    cpu.x
        .set((u32::from(scaled_offset) + u32::from(speed)) >> 16 != 0);
    object_slot::VELOCITY_X.write(object, speed);
    cpu.flags_move(speed);
    cpu.charge(28 + 84 + 112);
    cpu.rts()
}
