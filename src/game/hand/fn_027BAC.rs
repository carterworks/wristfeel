use crate::prelude::*;

const INSIDE: u8 = 0;
const OUTSIDE: u8 = 1;

pub fn routine_488_player_outside_x_range(cpu: &Cpu) -> Next {
    cpu.sync(0x027BAC)?;

    let object = cpu.a[0].long();
    // lea of an absolute short address sign-extends it, so a1 carries the high byte.
    let player = short_address(PLAYER_OBJECT);
    cpu.a[1].set_long(player);
    let player_x = player_object_layout::X.read(player);
    let entry_offset =
        u32::from(routine_488_object::RANGE_INDEX.read(object)) * PLAYER_X_RANGE_SIZE;
    cpu.d[1].set_long(entry_offset);
    let range = ROUTINE_488_PLAYER_X_RANGE_TABLE + entry_offset;
    cpu.a[2].set_long(range);
    // lsl.w #2 of a byte shifts out only zero bits, so X is clear.
    cpu.x.set(false);
    cpu.charge(56 + 84 + 84 + 28 + 84 + 42 + 28 + 56);

    let mut result = INSIDE;
    let lowest = player_x_range::LEFT_X.read(range);
    cpu.flags_cmp(player_x, lowest);
    cpu.charge(56);
    if (player_x as i16) < lowest as i16 {
        result = OUTSIDE;
        cpu.charge(70);
    } else {
        let highest = player_x_range::RIGHT_X.read(range);
        cpu.flags_cmp(player_x, highest);
        cpu.charge(56 + 84);
        if player_x as i16 > highest as i16 {
            result = OUTSIDE;
            cpu.charge(70);
        } else {
            cpu.charge(56);
        }
    }
    cpu.d[0].set_word(u16::from(result));
    cpu.flags_move(u16::from(result));
    cpu.charge(56 + 112);
    cpu.rts()
}
