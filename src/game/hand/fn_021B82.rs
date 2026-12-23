use crate::prelude::*;

const STARTED_BIT: u8 = 0x80;
const HIDDEN_FLAG: u8 = 0x02;
const TRIGGER_PLAYER_X: u16 = 0xE0;
const NEXT_STATE: u8 = 2;

pub fn object_hide_once_then_wait_for_player_x_e0(cpu: &Cpu) -> Next {
    cpu.sync(0x021B82)?;

    let object = cpu.a[0].long();
    let state = read_byte(object_slot::STATE.of(object));
    write_byte(object_slot::STATE.of(object), state | STARTED_BIT);
    cpu.charge(70 + 140 + 56 + 84 + 56);
    if state & STARTED_BIT != 0 {
        cpu.charge(70);
    } else {
        object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) | HIDDEN_FLAG);
        cpu.charge(56 + 140);
    }

    cpu.a[1].set_long(short_address(PLAYER_OBJECT));
    let player_x = player_object_layout::X.read(PLAYER_OBJECT);
    cpu.d[0].set_word(player_x);
    if (player_x as i16) < TRIGGER_PLAYER_X as i16 {
        cpu.flags_cmp(player_x, TRIGGER_PLAYER_X);
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    write_byte(object_slot::STATE.of(object), NEXT_STATE);
    cpu.flags_move(NEXT_STATE);
    cpu.charge(56 + 112 + 112);
    cpu.rts()
}
