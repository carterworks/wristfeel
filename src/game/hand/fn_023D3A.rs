use crate::prelude::*;

const FIRST_ZONE_START: u16 = 0x11CC;
const FIRST_ZONE_END: u16 = 0x1296;
const SECOND_ZONE_START: u16 = 0x133C;
const SECOND_ZONE_END: u16 = 0x140A;
const THIRD_ZONE_START: u16 = 0x14CC;
const THIRD_ZONE_LAST: u16 = 0x1680;

fn camera_below(cpu: &Cpu, camera: u16, limit: u16) -> bool {
    cpu.flags_cmp(camera, limit);
    let below = (camera as i16) < limit as i16;
    if below {
        cpu.charge(56 + 70);
    } else {
        cpu.charge(56 + 56);
    }
    below
}

fn camera_in_zone(cpu: &Cpu, camera: u16) -> bool {
    if camera_below(cpu, camera, FIRST_ZONE_START) {
        return false;
    }
    if camera_below(cpu, camera, FIRST_ZONE_END) {
        return true;
    }
    if camera_below(cpu, camera, SECOND_ZONE_START) {
        return false;
    }
    if camera_below(cpu, camera, SECOND_ZONE_END) {
        return true;
    }
    if camera_below(cpu, camera, THIRD_ZONE_START) {
        return false;
    }
    cpu.flags_cmp(camera, THIRD_ZONE_LAST);
    let inside = (camera as i16) <= THIRD_ZONE_LAST as i16;
    if inside {
        cpu.charge(56 + 56);
    } else {
        cpu.charge(56 + 70);
    }
    inside
}

pub fn object_state_by_camera_zone(cpu: &Cpu) -> Next {
    cpu.sync(0x023D3A)?;

    let camera = read_word(CAMERA_X.address);
    cpu.d[1].set_word(camera);

    let clocks: i64 = 84;
    let inside = camera_in_zone(cpu, camera);
    let table = if inside {
        CAMERA_ZONE_INSIDE_STATE_TABLE
    } else {
        CAMERA_ZONE_OUTSIDE_STATE_TABLE
    };
    let state = read_byte(table.wrapping_add(sign_extended(cpu.d[0].word())));
    level_object::STATE.write(cpu.a[0].long(), state);
    cpu.flags_move(state);
    cpu.charge(clocks + 154 + 112);
    cpu.rts()
}
