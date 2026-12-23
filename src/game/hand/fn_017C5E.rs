use crate::prelude::*;

const PAD_RIGHT: u8 = 0x08;
const PAD_LEFT: u8 = 0x04;

fn held_bit(mask: u8) -> u8 {
    pad_state_bytes::HELD.read(PAD1_STATE.address) & mask
}

pub fn player_turn_direction_from_pad(cpu: &Cpu) -> Next {
    cpu.sync(0x017C5E)?;
    let turn_max = level_start_position_layout::TURN_SPEED_MAX.read(LEVEL_START_POSITION.address);
    let turn_min = level_start_position_layout::TURN_SPEED_MIN.read(LEVEL_START_POSITION.address);
    cpu.d[5].set_long(u32::from(turn_max));
    cpu.d[6].set_long(u32::from(turn_min));
    let direction = TURN_DIRECTION.read();
    cpu.d[0].set_byte(direction);
    cpu.flags_move(direction);
    let turned_left = (direction as i8) < 0;
    cpu.charge(28 + 28 + 112 + 112 + 84);
    cpu.sync(0x017C72)?;
    let direction = cpu.d[0].byte();
    let stepping_down;
    let bound = if turned_left {
        let negative_max = cpu.d[5].word().wrapping_neg();
        let negative_min = cpu.d[6].word().wrapping_neg();
        cpu.d[5].set_word(negative_max);
        cpu.d[6].set_word(negative_min);
        cpu.flags_sub(0, u16::from(turn_min));
        let right_held = held_bit(PAD_RIGHT);
        cpu.z.set(right_held == 0);
        if right_held != 0 {
            stepping_down = true;
            cpu.charge(56 + 28 + 28 + 112 + 70);
            negative_max as u8
        } else {
            let left_held = held_bit(PAD_LEFT);
            cpu.z.set(left_held == 0);
            if left_held == 0 {
                cpu.charge(56 + 28 + 28 + 112 + 56 + 112 + 56 + 112);
                return cpu.rts();
            }
            stepping_down = false;
            cpu.charge(56 + 28 + 28 + 112 + 56 + 112 + 70);
            negative_min as u8
        }
    } else {
        let left_held = held_bit(PAD_LEFT);
        cpu.z.set(left_held == 0);
        if left_held != 0 {
            stepping_down = false;
            cpu.charge(70 + 112 + 70);
            cpu.d[5].byte()
        } else {
            let right_held = held_bit(PAD_RIGHT);
            cpu.z.set(right_held == 0);
            if right_held == 0 {
                cpu.charge(70 + 112 + 56 + 112 + 56 + 112);
                return cpu.rts();
            }
            stepping_down = true;
            cpu.charge(70 + 112 + 56 + 112 + 70);
            cpu.d[6].byte()
        }
    };
    let mut stepped;
    let past_bound = if stepping_down {
        stepped = direction.wrapping_sub(1);
        cpu.flags_sub(direction, 1);
        (stepped as i8) < bound as i8
    } else {
        stepped = direction.wrapping_add(1);
        cpu.flags_add(direction, 1);
        stepped as i8 > bound as i8
    };
    cpu.flags_cmp(stepped, bound);
    if past_bound {
        stepped = bound;
        cpu.charge(28 + 28 + 56 + 28 + 84 + 112);
    } else {
        cpu.charge(28 + 28 + 70 + 84 + 112);
    }
    cpu.d[0].set_byte(stepped);
    TURN_DIRECTION.write(stepped);
    cpu.flags_move(stepped);
    cpu.rts()
}
