use crate::prelude::*;

const HIDDEN_FLAG: u8 = 0x02;
const STATE_SHOWN: u8 = 0x10;

pub fn object_show_when_player_in_x_window(cpu: &Cpu) -> Next {
    cpu.sync(0x0230F8)?;

    let player = short_address(PLAYER_OBJECT);
    cpu.a[1].set_long(player);
    let player_x = player_object_layout::X.read(player);
    cpu.d[0].set_word(player_x);
    let row_offset = u32::from(level_object::SUBSTATE.read(cpu.a[0].long())) * X_WINDOW_LAYOUT_SIZE;
    cpu.d[1].set_long(row_offset);
    cpu.x.set(false);
    let row = PLAYER_X_WINDOW_TABLE + row_offset;

    let min = x_window_layout::MIN.read(row);
    cpu.d[2].set_word(min);
    cpu.flags_cmp(player_x, min);
    cpu.charge(70 + 56 + 84 + 28 + 84 + 28 + 28 + 98 + 28);
    if (player_x as i16) < min as i16 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(56);
    cpu.sync(0x023344)?;

    let max = x_window_layout::MAX.read(row);
    cpu.d[2].set_word(max);
    cpu.flags_cmp(player_x, max);
    if player_x as i16 > max as i16 {
        cpu.charge(98 + 28 + 70 + 112);
        return cpu.rts();
    }

    let flags = object_slot::FLAGS.read(cpu.a[0].long());
    cpu.z.set(flags & HIDDEN_FLAG == 0);
    object_slot::FLAGS.write(cpu.a[0].long(), flags & !HIDDEN_FLAG);
    object_slot::BLINK_MASK.write(cpu.a[0].long(), 0);
    level_object::STATE.write(cpu.a[0].long(), STATE_SHOWN);
    cpu.flags_move(STATE_SHOWN);
    cpu.charge(98 + 28 + 56 + 140 + 112 + 112 + 112);
    cpu.rts()
}
