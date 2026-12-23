use crate::prelude::*;

const NO_EDGE: u8 = 0;
const LOW_EDGE: u8 = 1;
const HIGH_EDGE: u8 = 2;

fn low_bound(object: u32, vertical: bool) -> u16 {
    if vertical {
        layout_region_object::TOP_Y.read(object)
    } else {
        layout_region_object::LEFT_X.read(object)
    }
}

fn high_bound(object: u32, vertical: bool) -> u16 {
    if vertical {
        layout_region_object::BOTTOM_Y.read(object)
    } else {
        layout_region_object::RIGHT_X.read(object)
    }
}

fn edge_reached(cpu: &Cpu, object: u32, vertical: bool, position: u16, velocity: u16) -> u8 {
    cpu.d[0].set_word(position);
    cpu.flags_move(velocity);
    if velocity == 0 {
        cpu.charge(84 + 84 + 70);
        return NO_EDGE;
    }
    if velocity as i16 > 0 {
        let high = high_bound(object, vertical);
        cpu.flags_cmp(position, high);
        if (position as i16) < high as i16 {
            cpu.charge(84 + 84 + 56 + 84 + 56 + 70);
            return NO_EDGE;
        }
        cpu.charge(84 + 84 + 56 + 84 + 56 + 56 + 112 + 140 + 70);
        return HIGH_EDGE;
    }
    let low = low_bound(object, vertical);
    cpu.flags_cmp(position, low);
    if position as i16 > low as i16 {
        cpu.charge(84 + 84 + 56 + 84 + 70 + 70);
        return NO_EDGE;
    }
    cpu.charge(84 + 84 + 56 + 84 + 70 + 56 + 112 + 140);
    LOW_EDGE
}

fn edge_position(cpu: &Cpu, object: u32, vertical: bool, reached: u8) -> u16 {
    let edge = if reached == HIGH_EDGE {
        high_bound(object, vertical)
    } else {
        low_bound(object, vertical)
    };
    cpu.flags_move(edge);
    edge
}

pub fn layout_region_stop_at_edges(cpu: &Cpu) -> Next {
    cpu.sync(0x029D8C)?;
    let object = cpu.a[0].long();
    let x = level_object::X.read(object);
    let reached = edge_reached(cpu, object, false, x, object_slot::VELOCITY_X.read(object));
    if reached != NO_EDGE {
        object_slot::VELOCITY_X.write(object, 0);
        level_object::X.write(object, edge_position(cpu, object, false, reached));
    }
    cpu.sync(0x029DC0)?;

    let object = cpu.a[0].long();
    let y = level_object::Y.read(object);
    let reached = edge_reached(cpu, object, true, y, object_slot::VELOCITY_Y.read(object));
    if reached != NO_EDGE {
        object_slot::VELOCITY_Y.write(object, 0);
        level_object::Y.write(object, edge_position(cpu, object, true, reached));
    }
    cpu.charge(112);
    cpu.rts()
}
