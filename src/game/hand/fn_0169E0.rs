use crate::prelude::*;

const HALF_DIRECTION: u8 = 4;
const DIRECTION_SHIFT: u8 = 3;
const FRAME_ROW_BYTES: u32 = 4;
const KEPT_FLAG_BITS: u8 = 0x3F;
const MODE_SHIFT: u8 = 4;
const SHARED_MODE: u8 = 4;
const SHARED_MODE_COLUMN: u8 = 3;
const FIRST_UPRIGHT_FRAME: u8 = 3;
const UPSIDE_DOWN_BIT: u8 = 0x40;

pub fn routine_2c_pose_from_owner_angle(cpu: &Cpu) -> Next {
    cpu.sync(0x0169E0)?;

    let object = cpu.a[0].long();
    // movea.w sign-extends the owner's word address, so a1 carries the high byte.
    let owner = sign_extended(level_object::OWNER.read(object));
    cpu.a[1].set_long(owner);
    let angle = player_object_layout::MOVE_ANGLE
        .read(owner)
        .wrapping_add(HALF_DIRECTION);
    let direction = u32::from(angle >> DIRECTION_SHIFT);
    cpu.d[1].set_long(direction);
    cpu.d[0].set_long(direction * FRAME_ROW_BYTES);
    let kept = object_slot::FLAGS.read(object) & KEPT_FLAG_BITS;
    cpu.a[2].set_long(OWNER_ANGLE_FLIP_TABLE);
    let flip = read_byte(OWNER_ANGLE_FLIP_TABLE + direction);
    cpu.d[3].set_long(u32::from(flip));
    let oriented = kept | flip;
    cpu.d[2].set_long(u32::from(oriented));
    object_slot::FLAGS.write(object, oriented);
    cpu.a[2].set_long(OWNER_ANGLE_FRAME_TABLE);
    let mode = player_object_layout::INTERACTION_MODE.read(owner);
    cpu.d[2].set_long(u32::from(mode));
    cpu.flags_move(mode);
    cpu.x.set(false);
    cpu.charge(
        84 + 28
            + 28
            + 84
            + 28
            + 84
            + 28
            + 28
            + 28
            + 28
            + 84
            + 84
            + 28
            + 98
            + 28
            + 84
            + 84
            + 28
            + 84,
    );

    cpu.sync(0x016A1A)?;
    let mut column = mode >> MODE_SHIFT;
    cpu.charge(98 + 56);
    if column == SHARED_MODE {
        column = SHARED_MODE_COLUMN;
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[2].set_long(u32::from(column));
    let frame_offset = cpu.d[0].word().wrapping_add(u16::from(column));
    cpu.d[0].set_word(frame_offset);
    let frame = read_byte(cpu.a[2].long().wrapping_add(sign_extended(frame_offset)));
    object_slot::FRAME.write(object, frame);
    cpu.flags_cmp(frame, FIRST_UPRIGHT_FRAME);
    cpu.charge(28 + 154 + 112);
    if frame >= FIRST_UPRIGHT_FRAME {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    let enable = routine_2c_object::VERTICAL_FLIP_ENABLE.read(object);
    cpu.flags_move(enable);
    if enable == 0 {
        cpu.charge(56 + 84 + 70 + 112);
        return cpu.rts();
    }
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags | UPSIDE_DOWN_BIT);
    cpu.z.set(flags & UPSIDE_DOWN_BIT == 0);
    cpu.charge(56 + 84 + 56 + 140 + 112);
    cpu.rts()
}
