use crate::prelude::*;

const VIEW_MARGIN_LEFT: u16 = 0x40;
const VIEW_SPAN: u16 = 0x140;

fn return_outside(cpu: &Cpu, outside: u32) {
    cpu.d[0].set_long(outside);
    cpu.flags_move(outside);
}

pub fn span_object_outside_view(cpu: &Cpu) -> Next {
    cpu.sync(0x0423D0)?;

    let object = cpu.a[0].long();
    let camera = read_word(CAMERA_X.address);
    let view_left = camera.wrapping_sub(VIEW_MARGIN_LEFT);
    cpu.flags_sub(camera, VIEW_MARGIN_LEFT);
    if view_left as i16 > span_object::LEFT_X.read(object) as i16 {
        return_outside(cpu, 1);
        cpu.charge(84 + 56 + 84 + 70 + 28 + 112);
        return cpu.rts();
    }

    let view_right = view_left.wrapping_add(VIEW_SPAN);
    cpu.flags_add(view_left, VIEW_SPAN);
    if (view_right as i16) < span_object::RIGHT_X.read(object) as i16 {
        return_outside(cpu, 1);
        cpu.charge(84 + 56 + 84 + 56 + 56 + 84 + 70 + 28 + 112);
        return cpu.rts();
    }
    return_outside(cpu, 0);
    cpu.charge(84 + 56 + 84 + 56 + 56 + 84 + 56 + 28 + 112);
    cpu.rts()
}
