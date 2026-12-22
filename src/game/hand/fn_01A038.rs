use crate::prelude::*;

const LAST_STEADY_FRAME: u8 = 0x1C;
const FIRST_SLOWING_FRAME: u8 = 0x24;
const LAST_BUTTON_LOCK_FRAME: u8 = 0x28;
const FINAL_FRAME: u8 = 0x34;
const DIRECTION_BITS: u8 = 0x0F;
const ACTION_BUTTONS: u8 = 0x60;
const SLOWING_STEP: u16 = 0x18;
const ENDED_SUBSTATE: u8 = 1;
const BUTTON_SUBSTATE: u8 = 2;

pub fn player_state_exit_by_frames(cpu: &Cpu) -> Next {
    cpu.sync(0x01A038)?;

    let player = cpu.a[0].long();
    let frames = player_object_layout::STATE_FRAMES.read(player);
    cpu.flags_cmp(frames, LAST_STEADY_FRAME);
    cpu.charge(112);
    if frames <= LAST_STEADY_FRAME {
        cpu.charge(70);
    } else {
        let direction = pad_state_bytes::HELD.read(PAD1_STATE.address) & DIRECTION_BITS;
        cpu.d[0].set_long(u32::from(direction));
        cpu.flags_move(direction);
        cpu.charge(56 + 28 + 84);
        if direction == 0 {
            cpu.charge(70);
        } else {
            cpu.a[1].set_long(PLAYER_HELD_DIRECTION_ANGLE_TABLE);
            let angle = read_byte(PLAYER_HELD_DIRECTION_ANGLE_TABLE + u32::from(direction));
            cpu.d[0].set_long(u32::from(angle));
            let aim = player_object_layout::AIM_ANGLE.read(player);
            cpu.flags_cmp(angle, aim);
            cpu.charge(56 + 84 + 98 + 84);
            if angle != aim {
                player_object_layout::SUBSTATE.write(player, ENDED_SUBSTATE);
                cpu.flags_move(ENDED_SUBSTATE);
                cpu.charge(70 + 112 + 112);
                return cpu.rts();
            }
            cpu.charge(56);
        }
    }
    let frames = player_object_layout::STATE_FRAMES.read(player);
    cpu.flags_cmp(frames, FIRST_SLOWING_FRAME);
    cpu.charge(112);
    if frames < FIRST_SLOWING_FRAME {
        cpu.charge(70);
    } else {
        let speed = player_object_layout::GROUND_SPEED.read(player);
        let slowed = speed.wrapping_sub(SLOWING_STEP);
        player_object_layout::GROUND_SPEED.write(player, slowed);
        cpu.flags_sub(speed, SLOWING_STEP);
        cpu.charge(56 + 140);
    }

    cpu.sync(0x01A066)?;
    let frames = player_object_layout::STATE_FRAMES.read(player);
    cpu.flags_cmp(frames, FINAL_FRAME);
    if frames == FINAL_FRAME {
        player_object_layout::SUBSTATE.write(player, ENDED_SUBSTATE);
        cpu.flags_move(ENDED_SUBSTATE);
        cpu.charge(112 + 70 + 112 + 112);
        return cpu.rts();
    }
    let buttons = pad_state_bytes::HELD.read(PAD1_STATE.address) & ACTION_BUTTONS;
    cpu.d[0].set_byte(buttons);
    cpu.flags_move(buttons);
    cpu.charge(112 + 56 + 84 + 56);
    if buttons == 0 {
        cpu.charge(56 + 112);
        return cpu.rts();
    }
    let frames = player_object_layout::STATE_FRAMES.read(player);
    cpu.flags_cmp(frames, LAST_BUTTON_LOCK_FRAME);
    cpu.charge(70 + 112);
    if frames <= LAST_BUTTON_LOCK_FRAME {
        cpu.charge(56 + 112);
        return cpu.rts();
    }
    player_object_layout::SUBSTATE.write(player, BUTTON_SUBSTATE);
    cpu.flags_move(BUTTON_SUBSTATE);
    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
