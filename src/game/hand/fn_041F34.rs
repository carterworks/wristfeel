use crate::prelude::*;

const STATUS_PROBE_X_PAST: u8 = 0x10;
const STATUS_PROBE_Y_AT_OR_BELOW: u8 = 0x20;

pub fn terrain_collision_test(cpu: &Cpu) -> Next {
    cpu.sync(0x041F34)?;

    let object = cpu.a[0].long();
    let probe_x = cpu.d[1].word();
    let probe_y = cpu.d[2].word();
    let position_x = read_word(object_slot::POSITION_X.of(object));
    let position_y = read_word(object_slot::POSITION_Y.of(object));

    let probe_x_past = probe_x > position_x;
    let probe_y_at_or_below = probe_y <= position_y;

    let mut status = read_byte(object_slot::STATUS.of(object));
    status &= !(STATUS_PROBE_X_PAST | STATUS_PROBE_Y_AT_OR_BELOW);
    if probe_x_past {
        status |= STATUS_PROBE_X_PAST;
    }
    if probe_y_at_or_below {
        status |= STATUS_PROBE_Y_AT_OR_BELOW;
    }
    write_byte(object_slot::STATUS.of(object), status);

    cpu.flags_cmp(probe_y, position_y);
    // bset #5 runs after the compare and sees bit 5 clear (bclr #5 just before), so Z is 1 on this
    // path.
    if probe_y_at_or_below {
        cpu.z.set(true);
    }

    if probe_x_past {
        cpu.charge(140 + 84 + 140 + 84 + 112 + 70);
    } else {
        cpu.charge(140 + 84 + 140 + 84 + 112 + 56 + 140);
    }
    if probe_y_at_or_below {
        cpu.charge(56 + 140);
    } else {
        cpu.charge(70);
    }
    cpu.rts()
}
