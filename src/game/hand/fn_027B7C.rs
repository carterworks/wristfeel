use crate::prelude::*;

const EVERY_8_FRAMES_MASK: u16 = 7;
const TRAIL_PAIRS: u8 = 4;

pub fn scene_3_player_trail_record(cpu: &Cpu) -> Next {
    cpu.sync(0x027B7C)?;

    let phase = FRAME_COUNTER.read() & EVERY_8_FRAMES_MASK;
    cpu.d[0].set_word(phase);
    cpu.flags_move(phase);
    if phase != 0 {
        cpu.charge(84 + 56 + 70 + 112);
        return cpu.rts();
    }
    cpu.charge(84 + 56 + 56);

    cpu.sync(0x027B86)?;
    // movea.w and lea of absolute short addresses sign-extend them into the high byte.
    cpu.a[1].set_long(short_address(SCENE_3_PLAYER_TRAIL));
    cpu.a[2].set_long(short_address(PLAYER_OBJECT));
    let mut pair = cpu.a[1].long();
    for _ in 1..TRAIL_PAIRS {
        write_long(pair, read_long(pair.wrapping_add(POSITION_PAIR_SIZE)));
        pair = pair.wrapping_add(POSITION_PAIR_SIZE);
    }
    position_pair::X.write(pair, player_object_layout::X.read(cpu.a[2].long()));
    let player_y = player_object_layout::Y.read(cpu.a[2].long());
    position_pair::Y.write(pair, player_y);
    cpu.flags_move(player_y);
    cpu.charge(56 + 56 + 168 + 196 + 196 + 140 + 140 + 112);
    cpu.rts()
}
