use crate::prelude::*;

pub fn linked_part_clamp_x(cpu: &Cpu) -> Next {
    cpu.sync(0x03A9DA)?;

    let x = read_word(LINKED_PART_X_FIXED.address);
    cpu.d[1].set_word(x);

    let mut bound: u16 = 0x3A0;
    cpu.charge(84 + 56 + 28);
    if (bound as i16) < x as i16 {
        cpu.charge(70);
    } else {
        bound = 0x320;
        cpu.charge(56 + 56 + 28);
        if (bound as i16) <= x as i16 {
            cpu.d[0].set_word(bound);
            cpu.flags_cmp(bound, x);
            cpu.charge(56 + 112);
            return cpu.rts();
        }
        cpu.charge(70);
    }

    cpu.d[0].set_word(bound);
    write_word(LINKED_PART_X_FIXED.address, bound);
    level_object::X.write(cpu.a[0].long(), bound);
    object_slot::VELOCITY_X.write(cpu.a[0].long(), 0);
    cpu.flags_move(0u16);
    cpu.charge(84 + 84 + 112 + 112);
    cpu.rts()
}
