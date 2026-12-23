use crate::prelude::*;

const ON_SCREEN_X_MIN: i16 = 0x60;
const ON_SCREEN_X_MAX: i16 = 0x1E0;
const ON_SCREEN_Y_MIN: i16 = 0x60;
const ON_SCREEN_Y_MAX: i16 = 0x180;

pub fn object_on_screen_test(cpu: &Cpu) -> Next {
    cpu.sync(0x0058C6)?;

    let object = cpu.a[0].long();
    let mut off_screen: u32 = 1;
    let screen_x = object_slot::SCREEN_X.read(object) as i16;
    cpu.d[0].set_word(screen_x as u16);
    if screen_x < ON_SCREEN_X_MIN {
        cpu.charge(84 + 56 + 70);
    } else if screen_x > ON_SCREEN_X_MAX {
        cpu.charge(84 + 56 + 56 + 56 + 70);
    } else {
        let screen_y = object_slot::SCREEN_Y.read(object) as i16;
        cpu.d[0].set_word(screen_y as u16);
        cpu.charge(84 + 56 + 56 + 56 + 56);
        if screen_y < ON_SCREEN_Y_MIN {
            cpu.charge(84 + 56 + 70);
        } else if screen_y > ON_SCREEN_Y_MAX {
            cpu.charge(84 + 56 + 56 + 56 + 70);
        } else {
            off_screen = 0;
            cpu.charge(84 + 56 + 56 + 56 + 56);
        }
    }

    cpu.d[0].set_long(off_screen);
    cpu.flags_move(off_screen);
    cpu.charge(28 + 112);
    cpu.rts()
}
