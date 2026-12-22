use crate::prelude::*;

const MATCH_DISTANCE: i16 = 0x20;

fn axis_distance(cpu: &Cpu, own: u16, target: u16) -> i16 {
    cpu.charge(84 + 84);
    if (own as i16) < target as i16 {
        cpu.x.set(true);
        cpu.charge(84);
        return (target as i16).wrapping_sub(own as i16);
    }
    cpu.x.set(own < target);
    cpu.charge(70);
    (own as i16).wrapping_sub(target as i16)
}

fn set_result(cpu: &Cpu, value: u16) {
    cpu.d[0].set_word(value);
    cpu.flags_move(value);
}

pub fn object_within_target_box(cpu: &Cpu) -> Next {
    cpu.sync(0x031640)?;

    let object = cpu.a[0].long();
    let target = sign_extended(object_slot::SPRITE_RECORD.read(object));
    cpu.a[1].set_long(target);
    cpu.charge(84);

    let distance_x = axis_distance(
        cpu,
        read_word(object_slot::POSITION_X.of(object)),
        read_word(object_slot::POSITION_X.of(target)),
    );
    cpu.charge(56);
    if distance_x > MATCH_DISTANCE {
        cpu.charge(70 + 56 + 112);
        set_result(cpu, 0);
        return cpu.rts();
    }
    cpu.charge(56);

    let distance_y = axis_distance(
        cpu,
        read_word(object_slot::POSITION_Y.of(object)),
        read_word(object_slot::POSITION_Y.of(target)),
    );
    cpu.charge(56);
    if distance_y > MATCH_DISTANCE {
        cpu.charge(70 + 56 + 112);
        set_result(cpu, 0);
        return cpu.rts();
    }
    cpu.charge(56 + 56 + 112);
    set_result(cpu, 1);
    cpu.rts()
}
