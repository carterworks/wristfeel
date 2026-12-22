use crate::prelude::*;

const STATE_STEP: u8 = 4;
const TERRAIN_OFFSET: u8 = 1;
const BOX_LAYER: u8 = 4;
const STATUS_HIGH_BIT_6: u8 = 0x40;
const WIDE_EXTENT: u8 = 0x10;
const NARROW_EXTENT: u8 = 8;
const TILE_STEP: u16 = 0x4F9;

pub fn routine_3d0_set_sprite_and_box(cpu: &Cpu) -> Next {
    cpu.sync(0x05068A)?;

    let object = cpu.a[0].long();
    let state = read_byte(object_slot::STATE.of(object));
    let next_state = state.wrapping_add(STATE_STEP);
    write_byte(object_slot::STATE.of(object), next_state);
    object_slot::TERRAIN_OFFSET.write(object, TERRAIN_OFFSET);
    object_slot::SCRIPT.write(object, ROUTINE_3D0_SPRITE_SCRIPT);
    object_slot::FRAME.write(object, 0);
    object_slot::LAYER.write(object, BOX_LAYER);
    let old_status = read_byte(object_slot::STATUS.of(object));
    write_byte(
        object_slot::STATUS.of(object),
        old_status | STATUS_HIGH_BIT_6,
    );
    // X comes from the addq; the moves and the bset after it leave X alone.
    cpu.flags_add(state, STATE_STEP);
    cpu.flags_move(BOX_LAYER);
    cpu.z.set(old_status & STATUS_HIGH_BIT_6 == 0);
    cpu.charge(70 + 112 + 112 + 168 + 112 + 112 + 140);

    cpu.sync(0x050760)?;

    object_size_bytes::SIZE_B_HIGH.write(object, WIDE_EXTENT);
    object_size_bytes::SIZE_A_HIGH.write(object, WIDE_EXTENT);
    object_size_bytes::SIZE_B_LOW.write(object, NARROW_EXTENT);
    object_size_bytes::SIZE_A_LOW.write(object, NARROW_EXTENT);
    let tile_base = object_slot::TILE_BASE.read(object);
    let moved_tile_base = tile_base.wrapping_add(TILE_STEP);
    object_slot::TILE_BASE.write(object, moved_tile_base);
    cpu.flags_add(tile_base, TILE_STEP);
    cpu.charge(112 + 112 + 112 + 112 + 140 + 112);
    cpu.rts()
}
