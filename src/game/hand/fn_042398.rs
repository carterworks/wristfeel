use crate::prelude::*;

const VIEW_MARGIN: u16 = 0x20;
const VIEW_SPAN: u16 = 0x160;
const OFF_SCREEN: u8 = 1;
const ON_SCREEN: u8 = 0;

fn view_near_edge(cpu: &Cpu, camera: u16) -> u16 {
    let edge = camera.wrapping_sub(VIEW_MARGIN);
    cpu.flags_sub(camera, VIEW_MARGIN);
    edge
}

fn view_far_edge(cpu: &Cpu, near_edge: u16) -> u16 {
    let edge = near_edge.wrapping_add(VIEW_SPAN);
    cpu.flags_add(near_edge, VIEW_SPAN);
    edge
}

fn set_result(cpu: &Cpu, result: u8) {
    cpu.d[0].set_long(u32::from(result));
    cpu.flags_move(u32::from(result));
}

pub fn layout_region_off_screen(cpu: &Cpu) -> Next {
    cpu.sync(0x042398)?;
    let object = cpu.a[0].long();
    let view_left = view_near_edge(cpu, read_word(CAMERA_X.address));
    cpu.d[0].set_word(view_left);
    let region_right = layout_region_object::RIGHT_X.read(object);
    cpu.flags_cmp(view_left, region_right);
    if view_left as i16 > region_right as i16 {
        set_result(cpu, OFF_SCREEN);
        cpu.charge(84 + 56 + 84 + 70 + 28 + 112);
        return cpu.rts();
    }
    let view_right = view_far_edge(cpu, view_left);
    cpu.d[0].set_word(view_right);
    let region_left = layout_region_object::LEFT_X.read(object);
    cpu.flags_cmp(view_right, region_left);
    if (view_right as i16) < region_left as i16 {
        set_result(cpu, OFF_SCREEN);
        cpu.charge(84 + 56 + 84 + 56 + 56 + 84 + 70 + 28 + 112);
        return cpu.rts();
    }
    cpu.charge(84 + 56 + 84 + 56 + 56 + 84 + 56);
    cpu.sync(0x0423B0)?;

    let object = cpu.a[0].long();
    let view_top = view_near_edge(cpu, read_word(CAMERA_Y.address));
    cpu.d[0].set_word(view_top);
    let region_bottom = layout_region_object::BOTTOM_Y.read(object);
    cpu.flags_cmp(view_top, region_bottom);
    if view_top as i16 > region_bottom as i16 {
        set_result(cpu, OFF_SCREEN);
        cpu.charge(84 + 56 + 84 + 70 + 28 + 112);
        return cpu.rts();
    }
    let view_bottom = view_far_edge(cpu, view_top);
    cpu.d[0].set_word(view_bottom);
    let region_top = layout_region_object::TOP_Y.read(object);
    cpu.flags_cmp(view_bottom, region_top);
    if (view_bottom as i16) < region_top as i16 {
        set_result(cpu, OFF_SCREEN);
        cpu.charge(84 + 56 + 84 + 56 + 56 + 84 + 70 + 28 + 112);
        return cpu.rts();
    }
    set_result(cpu, ON_SCREEN);
    cpu.charge(84 + 56 + 84 + 56 + 56 + 84 + 56 + 28 + 112);
    cpu.rts()
}
