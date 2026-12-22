use crate::prelude::*;

const NEAR_SPAWN_INDEX_LIMIT: u8 = 1;
const PARALLAX_MASK: u16 = 0x1FFF;
const NEAR_DIVISOR: u32 = 5;
const FAR_SHIFT: u8 = 2;
const FAR_CAMERA_MARGIN: u16 = 0x40;
const WRAP_STEP: u16 = 0x200;
const CAMERA_Y_SHIFT_NTSC: u8 = 5;
const CAMERA_Y_SHIFT_PAL: u8 = 6;

fn add_wrap_unless_camera_left(cpu: &Cpu, x: u16, camera_edge: u16) -> u16 {
    if (camera_edge as i16) < x as i16 {
        cpu.flags_cmp(camera_edge, x);
        cpu.charge(70);
        return x;
    }
    let wrapped = x.wrapping_add(WRAP_STEP);
    cpu.flags_add(x, WRAP_STEP);
    cpu.charge(56 + 56);
    wrapped
}

pub fn routine_22c_add_parallax(cpu: &Cpu) -> Next {
    cpu.sync(0x04A934)?;
    let mut object = cpu.a[0].long();
    let view_x = read_word(CAMERA_X.address);
    cpu.d[1].set_word(view_x);
    let spawn_index = routine_22c_object::SPAWN_INDEX.read(object);
    cpu.charge(84 + 112);

    if (spawn_index as i8) <= NEAR_SPAWN_INDEX_LIMIT as i8 {
        cpu.flags_cmp(spawn_index, NEAR_SPAWN_INDEX_LIMIT);
        cpu.charge(56);
        cpu.sync(0x04A940)?;

        let masked = cpu.d[1].word() & PARALLAX_MASK;
        let dividend = cpu.d[0].long() & 0xFFFF_0000 | u32::from(masked);
        cpu.d[0].set_long(dividend);
        cpu.flags_move(masked);
        let divide = divu_cycles(dividend, NEAR_DIVISOR as u16);
        let quotient = dividend / NEAR_DIVISOR;
        if quotient <= 0xFFFF {
            cpu.d[0].set_long(quotient | (dividend % NEAR_DIVISOR) << 16);
            cpu.flags_move(quotient as u16);
            cpu.refresh_skip(28 + 56 + 7 * divide);
        } else {
            cpu.v.set(true);
        }
        cpu.charge(28 + 56 + 28 + 7 * divide);
        cpu.sync(0x04A94A)?;

        object = cpu.a[0].long();
        let lag = cpu.d[0].word();
        let start = cpu.d[1].word();
        let lagged = start.wrapping_sub(lag);
        let object_x = read_word(object_slot::POSITION_X.of(object));
        let x = lagged.wrapping_add(object_x);
        // add.w is the last instruction that sets X unless the wrap step follows
        cpu.x
            .set((u32::from(lagged) + u32::from(object_x)) >> 16 != 0);
        let edge = read_word(CAMERA_X.address);
        cpu.d[0].set_word(edge);
        let wrapped = add_wrap_unless_camera_left(cpu, x, edge);
        cpu.d[1].set_word(wrapped);
        cpu.charge(28 + 84 + 84 + 28);
        if wrapped != x {
            cpu.charge(70);
        }
    } else {
        let lag = (view_x & PARALLAX_MASK) >> FAR_SHIFT;
        let lagged = view_x.wrapping_sub(lag);
        let x = lagged.wrapping_add(read_word(object_slot::POSITION_X.of(object)));
        let view_edge = read_word(CAMERA_X.address);
        let edge = view_edge.wrapping_sub(FAR_CAMERA_MARGIN);
        // subi is the last instruction that sets X unless the wrap step follows
        cpu.x.set(view_edge < FAR_CAMERA_MARGIN);
        cpu.d[0].set_word(edge);
        let wrapped = add_wrap_unless_camera_left(cpu, x, edge);
        cpu.d[1].set_word(wrapped);
        cpu.charge(70 + 28 + 56 + 70 + 28 + 84 + 84 + 56 + 28);
    }
    cpu.sync(0x04A97E)?;

    let view_y = read_word(CAMERA_Y.address);
    cpu.charge(84 + 28 + 84);
    let shift = if IS_PAL.read() != 0 {
        cpu.charge(56 + 126 + 70);
        CAMERA_Y_SHIFT_PAL
    } else {
        cpu.charge(70 + 112);
        CAMERA_Y_SHIFT_NTSC
    };
    let lag_y = view_y >> shift;
    let offset_y = view_y.wrapping_sub(lag_y);
    cpu.d[0].set_word(lag_y);
    cpu.d[2].set_word(offset_y);
    write_word(object_slot::POSITION_X.of(cpu.a[0].long()), cpu.d[1].word());
    let y = read_word(object_slot::POSITION_Y.of(cpu.a[0].long()));
    let moved_y = y.wrapping_add(offset_y);
    write_word(object_slot::POSITION_Y.of(cpu.a[0].long()), moved_y);
    cpu.flags_add(y, offset_y);
    cpu.charge(28 + 84 + 112 + 112);
    cpu.rts()
}
