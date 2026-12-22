use crate::prelude::*;

fn coordinate_outside(cpu: &Cpu, coordinate: u16) -> bool {
    cpu.charge(112);
    if (coordinate as i16) < 5 {
        cpu.charge(70);
        return true;
    }
    cpu.charge(56 + 112);
    if coordinate as i16 > 0x1F0 {
        cpu.charge(70);
        return true;
    }
    cpu.charge(56);
    false
}

pub fn object_outside_screen_margin(cpu: &Cpu) -> Next {
    cpu.sync(0x042370)?;

    let outside = coordinate_outside(cpu, object_slot::SCREEN_X.read(cpu.a[0].long()))
        || coordinate_outside(cpu, object_slot::SCREEN_Y.read(cpu.a[0].long()));

    cpu.d[0].set_long(u32::from(outside));
    cpu.flags_move(cpu.d[0].long());
    cpu.charge(28 + 112);
    cpu.rts()
}
