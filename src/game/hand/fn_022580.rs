use crate::prelude::*;

const RIGHT_EDGE_X: u16 = 0x1E48;
const LEFT_EDGE_X: u16 = 0x1DE0;

fn stop_at_edge(cpu: &Cpu, object: u32, edge: u16) {
    cpu.d[0].set_word(edge);
    write_word(object_slot::POSITION_X.of(object), edge);
    object_slot::VELOCITY_X.write(object, 0);
    cpu.flags_move(0u16);
}

pub fn object_clamp_x_and_stop_at_edges(cpu: &Cpu) -> Next {
    cpu.sync(0x022580)?;

    let object = cpu.a[0].long();
    let x = read_word(object_slot::POSITION_X.of(object));

    if x as i16 > RIGHT_EDGE_X as i16 {
        stop_at_edge(cpu, object, RIGHT_EDGE_X);
        cpu.charge(56 + 84 + 70 + 84 + 112 + 112);
        return cpu.rts();
    }

    if (x as i16) < LEFT_EDGE_X as i16 {
        stop_at_edge(cpu, object, LEFT_EDGE_X);
        cpu.charge(56 + 84 + 56 + 56 + 84 + 70 + 84 + 112 + 112);
        return cpu.rts();
    }

    cpu.d[0].set_word(LEFT_EDGE_X);
    cpu.flags_cmp(LEFT_EDGE_X, x);
    cpu.charge(56 + 84 + 56 + 56 + 84 + 56 + 112);
    cpu.rts()
}
