use crate::prelude::*;

const DIRECTION_BITS: u8 = 0x0F;
const FAST_BUTTONS: u8 = 0x70;
const SLOW_SHIFT: i64 = 10;
const FAST_SHIFT: u32 = 12;

fn shift_left(cpu: &Cpu, value: u16, count: u32) -> u16 {
    let shifted = value << count;
    cpu.flags_move(shifted);
    let is_carried = value >> (16 - count) & 1 != 0;
    cpu.c.set(is_carried);
    cpu.x.set(is_carried);
    shifted
}

pub fn object_velocity_from_pad(cpu: &Cpu) -> Next {
    cpu.sync(0x0155B2)?;

    let object = cpu.a[0].long();
    let held = pad_state_bytes::HELD.read(PAD1_STATE.address);
    cpu.d[3].set_byte(held);
    let entry_offset = u32::from(held & DIRECTION_BITS) * POSITION_PAIR_SIZE;
    let entry = PAD_DIRECTION_VELOCITY_TABLE + entry_offset;
    cpu.a[1].set_long(PAD_DIRECTION_VELOCITY_TABLE);
    let base_x = position_pair::X.read(entry);
    let base_y = position_pair::Y.read(entry);
    cpu.d[1].set_word(base_x);
    cpu.d[2].set_word(base_y);
    cpu.charge(84 + 28 + 56 + 42 + 28 + 84 + 98 + 98 + 28 + 56);

    let fast = held & FAST_BUTTONS;
    cpu.d[3].set_byte(fast);
    cpu.flags_move(fast);
    // lsl.w #2 of a 4-bit value shifts out only zero bits, so X is clear.
    cpu.x.set(false);
    let mut shift = SLOW_SHIFT;
    if fast == 0 {
        cpu.charge(70);
    } else {
        shift = i64::from(FAST_SHIFT);
        cpu.flags_move(FAST_SHIFT);
        cpu.charge(56 + 28);
    }
    cpu.d[0].set_long(shift as u32);

    cpu.sync(0x0155D6)?;
    // A shift by a register count holds the bus for 2 clocks per bit, which moves the refresh
    // deadline.
    cpu.refresh_skip(14 * shift);
    let velocity_x = shift_left(cpu, base_x, shift as u32);
    cpu.d[1].set_word(velocity_x);
    cpu.charge(42 + 14 * shift);

    cpu.sync(0x0155D8)?;
    cpu.refresh_skip(14 * shift);
    let velocity_y = shift_left(cpu, base_y, shift as u32);
    cpu.d[2].set_word(velocity_y);
    cpu.charge(42 + 14 * shift);

    cpu.sync(0x0155DA)?;
    object_slot::VELOCITY_X.write(object, velocity_x);
    object_slot::VELOCITY_Y.write(object, velocity_y);
    cpu.flags_move(velocity_y);
    cpu.charge(84 + 84 + 112);
    cpu.rts()
}
