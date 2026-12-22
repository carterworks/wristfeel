use crate::prelude::*;

const NEAR_X: i16 = 0x80;
const NEAR_Y: i16 = 0x40;
const FAR: u16 = 1;

fn distance(cpu: &Cpu, from: u16, to: u16) -> u16 {
    let difference = from.wrapping_sub(to);
    if from as i16 >= to as i16 {
        // sub.w leaves its borrow in X.
        cpu.x.set(from < to);
        cpu.charge(70);
        return difference;
    }
    // neg.w leaves X set unless the operand was zero, which it cannot be here.
    cpu.x.set(true);
    cpu.charge(56 + 28);
    difference.wrapping_neg()
}

pub fn routine_330_player_far_from_home(cpu: &Cpu) -> Next {
    cpu.sync(0x042E9C)?;

    let object = cpu.a[0].long();
    let player_x = player_object_layout::X.read(PLAYER_OBJECT);
    let player_y = player_object_layout::Y.read(PLAYER_OBJECT);
    cpu.charge(84 + 84 + 84);
    let mut far = false;

    let dx = distance(cpu, player_x, routine_330_object::HOME_X.read(object));
    cpu.d[0].set_word(dx);
    cpu.d[1].set_word(player_y);
    cpu.charge(56);
    if dx as i16 > NEAR_X {
        far = true;
        cpu.charge(70);
    } else {
        cpu.charge(56 + 84);
        let dy = distance(cpu, player_y, routine_330_object::HOME_Y.read(object));
        cpu.d[1].set_word(dy);
        cpu.charge(56);
        if dy as i16 > NEAR_Y {
            far = true;
            cpu.charge(70);
        } else {
            cpu.charge(56);
        }
    }

    if far {
        cpu.d[0].set_word(FAR);
        cpu.flags_move(FAR);
    } else {
        cpu.d[0].set_long(cpu.d[0].long() & 0xFFFF_FF00);
        cpu.flags_move(0u8);
    }
    cpu.charge(56 + 112);
    cpu.rts()
}
