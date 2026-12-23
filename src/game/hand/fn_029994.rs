use crate::prelude::*;

const CHILD_COUNT: u32 = 3;
const CHILD_ROUTINE: u16 = 0x02D4;
const CHILD_SIGNALS: u16 = 0x0101;
const MIDDLE_AREA: u16 = 8;
const POSITION_GROUP_BYTES: u32 = 0x10;
const POSITION_PAIR_BYTES: u16 = 4;
const FRAME_PARITY_BIT: u16 = 1;
const PAIR_SHIFT: u8 = 2;

pub fn routine_2c8_spawn_children(cpu: &Cpu) -> Next {
    cpu.sync(0x029994)?;

    let parent = cpu.a[0].long();
    // movea.w sign-extends the parent's word address, so a1 carries the high byte.
    cpu.a[1].set_long(short_address(parent));
    cpu.d[7].set_long(CHILD_COUNT - 1);
    cpu.d[0].set_word(0);
    let pair_offset = (FRAME_COUNTER.read() & FRAME_PARITY_BIT) << PAIR_SHIFT;
    cpu.d[1].set_word(pair_offset);
    cpu.x.set(false);
    cpu.a[2].set_long(ROUTINE_2C8_CHILD_POSITION_TABLE);
    let area = PLAYER_AREA_INDEX.read();
    cpu.flags_cmp(area, MIDDLE_AREA);
    cpu.charge(28 + 28 + 56 + 84 + 56 + 70 + 84 + 112);
    if (area as i16) < MIDDLE_AREA as i16 {
        cpu.charge(70);
    } else if area == MIDDLE_AREA {
        cpu.a[2].advance(POSITION_GROUP_BYTES);
        cpu.charge(56 + 70 + 84);
    } else {
        cpu.a[2].advance(2 * POSITION_GROUP_BYTES);
        cpu.charge(56 + 56 + 84 + 84);
    }

    loop {
        cpu.sync(0x0299BE)?;
        let child = sign_extended(object_slot::NEXT.read(cpu.a[1].long()));
        cpu.a[1].set_long(child);
        object_slot::ROUTINE.write(child, CHILD_ROUTINE);
        routine_2d4_object::X_LIMITS.write(child, routine_2c8_object::CHILD_X_LIMITS.read(parent));
        let y_limits = routine_2c8_object::CHILD_Y_LIMITS.read(parent);
        routine_2d4_object::Y_LIMITS.write(child, y_limits);
        cpu.flags_move(y_limits);
        cpu.charge(84 + 84 + 196 + 196);

        cpu.sync(0x0299D2)?;
        object_slot::SIGNAL_FLAGS.write(child, CHILD_SIGNALS);
        let part = cpu.d[0].word();
        routine_2d4_object::PART_INDEX.write(child, part as u8);
        let pair = cpu.a[2].long().wrapping_add(sign_extended(cpu.d[1].word()));
        write_word(
            object_slot::POSITION_X.of(child),
            position_pair::X.read(pair),
        );
        write_word(
            object_slot::POSITION_Y.of(child),
            position_pair::Y.read(pair),
        );
        cpu.d[0].set_word(part.wrapping_add(1));
        let offset = cpu.d[1].word();
        let next_offset = offset.wrapping_add(POSITION_PAIR_BYTES);
        cpu.d[1].set_word(next_offset);
        cpu.flags_add(offset, POSITION_PAIR_BYTES);
        let count = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(count);
        if count == 0xFFFF {
            cpu.charge(112 + 84 + 154 + 154 + 28 + 28 + 98 + 112);
            return cpu.rts();
        }
        cpu.charge(112 + 84 + 154 + 154 + 28 + 28 + 70);
    }
}
