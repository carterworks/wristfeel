use crate::prelude::*;

const VISIBLE_LEFT: i16 = 0x80;
const VISIBLE_RIGHT: u16 = 0x1C0;

fn return_through_object_free(cpu: &Cpu) {
    write_long(cpu.a[7].long(), OBJECT_FREE_CLEARING_PLAYER_ACTION_STATE);
    cpu.flags_move(OBJECT_FREE_CLEARING_PLAYER_ACTION_STATE);
}

pub fn object_free_when_off_screen_x(cpu: &Cpu) -> Next {
    cpu.sync(0x03BE38)?;

    let screen_x = object_slot::SCREEN_X.read(cpu.a[0].long()) as i16;

    if screen_x <= VISIBLE_LEFT {
        return_through_object_free(cpu);
        cpu.charge(112 + 70 + 140 + 112);
    } else if screen_x >= VISIBLE_RIGHT as i16 {
        return_through_object_free(cpu);
        cpu.charge(112 + 56 + 112 + 70 + 140 + 112);
    } else {
        cpu.flags_cmp(screen_x as u16, VISIBLE_RIGHT);
        cpu.charge(112 + 56 + 112 + 56 + 112);
    }
    cpu.rts()
}
