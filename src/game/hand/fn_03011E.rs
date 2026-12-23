use crate::prelude::*;

const CARRIED_OFFSET_LEFT: u16 = 4;
const CARRIED_OFFSET_UP: u16 = 0x16;

pub fn carrier_object_place_carried(cpu: &Cpu) -> Next {
    cpu.sync(0x03011E)?;

    let carrier = cpu.a[0].long();
    let carried = carrier_object::CARRIED_OBJECT.read(carrier);
    cpu.flags_move(carried);
    if carried == 0 {
        cpu.charge(84 + 56 + 112);
        return cpu.rts();
    }

    cpu.a[1].set_long(sign_extended(carried));
    level_object::X.write(cpu.a[1].long(), level_object::X.read(carrier));
    level_object::Y.write(cpu.a[1].long(), level_object::Y.read(carrier));

    let x = level_object::X.read(cpu.a[1].long());
    let placed_x = x.wrapping_sub(CARRIED_OFFSET_LEFT);
    level_object::X.write(cpu.a[1].long(), placed_x);
    let y = level_object::Y.read(cpu.a[1].long());
    let placed_y = y.wrapping_sub(CARRIED_OFFSET_UP);
    level_object::Y.write(cpu.a[1].long(), placed_y);
    cpu.flags_sub(y, CARRIED_OFFSET_UP);

    cpu.charge(84 + 70 + 84 + 140 + 140 + 112 + 140 + 112);
    cpu.rts()
}
