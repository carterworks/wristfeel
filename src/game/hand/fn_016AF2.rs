use crate::prelude::*;

const STATE_NUMBER_MASK: u8 = 0x7F;
const STATE_SPECIAL_A: u8 = 0x07;
const STATE_SPECIAL_B: u8 = 0x1A;
const STATUS_SECOND_TABLE: u8 = 0x80;
const TERRAIN_ALTERNATE_TABLES: u8 = 0x01;
const FRAME_TABLE_BYTES: u32 = 0x20;
const FLIP_TABLE_BYTES: u32 = 0x10;
const KEEP_LOW_FLAGS: u8 = 0x3F;
const ANGLE_ROUNDING: u8 = 8;
const ANGLE_SECTOR_SHIFT: u8 = 4;
const SECOND_ROW_OFFSET: u16 = 0x10;
const ALTERNATE_FRAME_ENABLED: u8 = 0x02;
const ALTERNATE_FRAME_PHASE: u8 = 0x02;
const ALTERNATE_FRAME_STEP: u8 = 3;

fn is_special(cpu: &Cpu, state: u8) -> bool {
    cpu.flags_cmp(state, STATE_SPECIAL_A);
    cpu.charge(56);
    if state == STATE_SPECIAL_A {
        cpu.charge(70);
        return true;
    }
    cpu.flags_cmp(state, STATE_SPECIAL_B);
    cpu.charge(56 + 56);
    if state == STATE_SPECIAL_B {
        cpu.charge(70);
        return true;
    }
    cpu.charge(56 + 70);
    false
}

/// Every other pair of frames shows the slot's second picture.
fn alternate_frame(cpu: &Cpu, slot: u32) {
    let alternate = grid_slot_object::ALTERNATE_FRAME_FLAGS.read(slot);
    cpu.z.set(alternate & ALTERNATE_FRAME_ENABLED == 0);
    cpu.charge(112);
    if alternate & ALTERNATE_FRAME_ENABLED != 0 {
        let frames = grid_slot_object::FRAME_COUNT.read(slot);
        cpu.z.set(frames & ALTERNATE_FRAME_PHASE == 0);
        cpu.charge(56 + 112);
        if frames & ALTERNATE_FRAME_PHASE != 0 {
            let shown = object_slot::FRAME.read(slot);
            let alternate_frame = shown.wrapping_add(ALTERNATE_FRAME_STEP);
            object_slot::FRAME.write(slot, alternate_frame);
            cpu.flags_add(shown, ALTERNATE_FRAME_STEP);
            cpu.charge(56 + 112);
        } else {
            cpu.charge(70);
        }
    } else {
        cpu.charge(70);
    }
}

pub fn grid_slot_pick_frame(cpu: &Cpu) -> Next {
    cpu.sync(0x016AF2)?;
    let slot = cpu.a[0].long();
    let mut player = sign_extended(level_object::OWNER.read(slot));
    cpu.a[1].set_long(player);
    cpu.a[2].set_long(GRID_SLOT_FRAME_TABLE);
    cpu.a[3].set_long(GRID_SLOT_FLIP_TABLE);
    let state = player_object_layout::STATE.read(player) & STATE_NUMBER_MASK;
    cpu.d[1].set_long(u32::from(state));
    cpu.charge(84 + 84 + 84 + 28 + 84);
    let mut check_terrain = true;
    if is_special(cpu, state) {
        cpu.sync(0x016B16)?;
        player = cpu.a[1].long();
        cpu.a[2].set_long(GRID_SLOT_FRAME_SPECIAL_TABLES);
        cpu.a[3].set_long(GRID_SLOT_FLIP_SPECIAL_TABLES);
        let status = player_object_layout::STATUS.read(player);
        cpu.z.set(status & STATUS_SECOND_TABLE == 0);
        cpu.charge(84 + 84 + 112);
        if status & STATUS_SECOND_TABLE != 0 {
            cpu.a[2].advance(FRAME_TABLE_BYTES);
            cpu.a[3].advance(FLIP_TABLE_BYTES);
            cpu.charge(56 + 84 + 84 + 70);
            check_terrain = false;
        } else {
            cpu.charge(70);
        }
    }
    if check_terrain {
        let terrain_bits = player_object_layout::TERRAIN_RESPONSE_BITS.read(player);
        cpu.z.set(terrain_bits & TERRAIN_ALTERNATE_TABLES == 0);
        cpu.charge(112);
        if terrain_bits & TERRAIN_ALTERNATE_TABLES != 0 {
            cpu.a[2].set_long(GRID_SLOT_FRAME_TERRAIN_TABLE);
            cpu.a[3].set_long(GRID_SLOT_FLIP_TERRAIN_TABLE);
            cpu.charge(56 + 84 + 84);
        } else {
            cpu.charge(70);
        }
    }
    cpu.sync(0x016B48)?;
    let slot = cpu.a[0].long();
    let player = cpu.a[1].long();
    let rounded_angle = player_object_layout::MOVE_ANGLE
        .read(player)
        .wrapping_add(ANGLE_ROUNDING);
    cpu.x
        .set(rounded_angle >> (ANGLE_SECTOR_SHIFT - 1) & 1 != 0);
    let mut index = u16::from(rounded_angle >> ANGLE_SECTOR_SHIFT);
    let flip_bits = read_byte(cpu.a[3].long().wrapping_add(u32::from(index)));
    let slot_flags = object_slot::FLAGS.read(slot) & KEEP_LOW_FLAGS | flip_bits;
    cpu.d[1].set_long(u32::from(slot_flags));
    object_slot::FLAGS.write(slot, slot_flags);
    let row = level_object::SLOT_ROW.read(slot);
    cpu.flags_move(row);
    cpu.charge(28 + 84 + 28 + 98 + 28 + 84 + 98 + 84 + 84);
    if row == 0 {
        cpu.charge(70);
    } else {
        let row_index = index.wrapping_add(SECOND_ROW_OFFSET);
        cpu.flags_add(index, SECOND_ROW_OFFSET);
        index = row_index;
        cpu.charge(56 + 56);
    }
    cpu.d[0].set_long(u32::from(index));
    cpu.sync(0x016B6A)?;
    let slot = cpu.a[0].long();
    let player = cpu.a[1].long();
    let index = cpu.d[0].word();
    let frame = read_byte(cpu.a[2].long().wrapping_add(u32::from(index)));
    object_slot::FRAME.write(slot, frame);
    cpu.flags_move(frame);
    let terrain_bits = player_object_layout::TERRAIN_RESPONSE_BITS.read(player);
    cpu.z.set(terrain_bits & TERRAIN_ALTERNATE_TABLES == 0);
    cpu.charge(154 + 112);
    if terrain_bits & TERRAIN_ALTERNATE_TABLES != 0 {
        cpu.charge(56 + 112);
        return cpu.rts();
    }
    cpu.charge(70);
    alternate_frame(cpu, slot);
    cpu.charge(112);
    cpu.rts()
}
