use crate::prelude::*;

const STATE_STEP: u8 = 4;
const TERRAIN_OFFSET: u8 = 1;
const STATUS_HIGH_BIT_6: u8 = 0x40;
const STATUS_HIGH_BIT_2: u8 = 0x04;
const BOTH_SIZES: u32 = 0x0808_0808;
const MAPPING: u8 = 1;
const START_RIGHT: u16 = 0x18;
const START_DOWN: u16 = 0x10;

pub fn routine_3d8_init(cpu: &Cpu) -> Next {
    cpu.sync(0x050CC2)?;
    let object = cpu.a[0].long();
    let state = read_byte(object_slot::STATE.of(object));
    let next_state = state.wrapping_add(STATE_STEP);
    write_byte(object_slot::STATE.of(object), next_state);
    object_slot::TERRAIN_OFFSET.write(object, TERRAIN_OFFSET);
    let status = read_byte(object_slot::STATUS.of(object));
    write_byte(object_slot::STATUS.of(object), status | STATUS_HIGH_BIT_6);
    let status = read_byte(object_slot::STATUS.of(object));
    write_byte(object_slot::STATUS.of(object), status | STATUS_HIGH_BIT_2);
    write_long(object_slot::VELOCITY_X.of(object), 0);
    write_long(object_slot::SIZE_A.of(object), BOTH_SIZES);
    object_slot::MAPPING.write(object, MAPPING);
    // X comes from the addq; the moves and the bsets after it leave X alone.
    cpu.x
        .set((u16::from(state) + u16::from(STATE_STEP)) >> 8 != 0);
    cpu.flags_move(MAPPING);
    cpu.charge(70 + 112 + 112 + 140 + 140 + 168 + 168 + 112);
    cpu.sync(0x050D98)?;

    let x = read_word(object_slot::POSITION_X.of(object));
    let y = read_word(object_slot::POSITION_Y.of(object));
    routine_3d8_object::HOME_X.write(object, x);
    routine_3d8_object::HOME_Y.write(object, y);
    let start_x = x.wrapping_add(START_RIGHT);
    let start_y = y.wrapping_add(START_DOWN);
    cpu.d[1].set_word(start_x);
    cpu.d[2].set_word(start_y);
    write_word(object_slot::POSITION_X.of(object), start_x);
    write_word(object_slot::POSITION_Y.of(object), start_y);
    routine_3d8_object::SLIDE_OFFSET.write(object, 0);
    object_slot::FRAME.write(object, 0);
    cpu.flags_move(0u8);
    // addi.w #0x10,d2 is the last instruction that sets X
    cpu.x.set((u32::from(y) + u32::from(START_DOWN)) >> 16 != 0);
    cpu.charge(84 + 84 + 84 + 84 + 56 + 56 + 84 + 84 + 112 + 112 + 112);
    cpu.rts()
}
