use crate::prelude::*;

const BELOW_MARGIN: u8 = 0x10;

pub fn object_place_previous_below(cpu: &Cpu) -> Next {
    cpu.sync(0x01AF3C)?;

    let object = cpu.a[0].long();
    let frame_timer = object_slot::FRAME_TIMER.read(object);
    cpu.flags_move(frame_timer);
    if frame_timer != 0 {
        cpu.charge(84 + 70 + 112);
        return cpu.rts();
    }

    cpu.a[1].set_long(sign_extended(object_slot::PREVIOUS.read(object)));
    let height = object_size_bytes::SIZE_B_LOW.read(cpu.a[1].long());
    let margin = u16::from(height.wrapping_add(BELOW_MARGIN));
    cpu.flags_add(height, BELOW_MARGIN);
    let own_y = level_object::Y.read(object);
    let y = margin.wrapping_add(own_y);
    cpu.flags_add(margin, own_y);
    cpu.d[0].set_long(u32::from(y));
    level_object::Y.write(cpu.a[1].long(), y);
    cpu.a[2].set_long(sign_extended(
        carrier_object::CARRIED_OBJECT.read(cpu.a[1].long()),
    ));
    level_object::Y.write(cpu.a[2].long(), y);
    cpu.flags_move(y);

    cpu.charge(84 + 84 + 84 + 28 + 84 + 56 + 84 + 84 + 84 + 84 + 112);
    cpu.rts()
}
