use crate::prelude::*;

const PAD_LEFT_RIGHT: u8 = 0x0C;
const PAD_ABC: u8 = 0x70;

const PLAYER_ATTACHED_BIT: u8 = 0x04;
const PENDING_BIT: u8 = 0x80;
const IDLE_TIMER_DONE: u8 = 0x80;
const HELD_TIMER_DONE: u8 = 0x10;

const ATTACH_FREE: u8 = 0;
const ATTACH_RELEASE_HELD: u8 = 1;
const ATTACH_THROW: u8 = 3;
const ATTACH_THROWN: u8 = 4;
const ATTACH_RELEASE_THROWN: u8 = 5;

const STATE_HOLD: u16 = 0x090B;
const STATE_THROW: u16 = 0x090C;

/// d0.b and the flags must end as the original's last test left them, because the caller can observe both.
fn has_input_or_motion(cpu: &Cpu) -> bool {
    let left_right = pad_state_bytes::HELD.read(PAD1_STATE.address) & PAD_LEFT_RIGHT;
    cpu.d[0].set_byte(left_right);
    cpu.flags_move(left_right);
    cpu.charge(84 + 56);
    if left_right != 0 {
        cpu.charge(70);
        return true;
    }
    cpu.charge(56);

    let abc = pad_state_bytes::NEWLY_PRESSED.read(PAD1_STATE.address) & PAD_ABC;
    cpu.d[0].set_byte(abc);
    cpu.flags_move(abc);
    cpu.charge(84 + 56);
    if abc != 0 {
        cpu.charge(70);
        return true;
    }
    cpu.charge(56);

    let velocity = read_long(object_slot::VELOCITY_X.of(cpu.a[0].long()));
    cpu.flags_move(velocity);
    cpu.charge(112);
    if velocity != 0 {
        cpu.charge(70);
        return true;
    }
    cpu.charge(56);
    false
}

fn clear_idle_timer_and_action(cpu: &Cpu) {
    let player = cpu.a[0].long();
    write_word(player_object_layout::IDLE_TIMER.of(player), 0);
    player_object_layout::IDLE_ACTION.write(player, 0);
    cpu.flags_move(0u8);
}

fn increment_idle_timer(cpu: &Cpu) {
    let player = cpu.a[0].long();
    let timer = player_object_layout::IDLE_TIMER.read(player);
    player_object_layout::IDLE_TIMER.write(player, timer.wrapping_add(1));
    cpu.flags_add(timer, 1);
}

/// Returns whether it was pending already.
fn set_action_pending(cpu: &Cpu) -> bool {
    let player = cpu.a[0].long();
    let action = player_object_layout::IDLE_ACTION.read(player);
    player_object_layout::IDLE_ACTION.write(player, action | PENDING_BIT);
    cpu.z.set(action & PENDING_BIT == 0);
    action & PENDING_BIT != 0
}

fn reset_animation_and_detach(cpu: &Cpu) {
    let player = cpu.a[0].long();
    object_slot::FRAME_TIMER.write(player, 0);
    object_slot::FRAME_INDEX.write(player, 0);
    object_slot::ANIMATION.write(player, 0);
    write_word(player_object_layout::STATE_FRAMES.of(player), 0);
    cpu.flags_move(0u8);
    let flags = object_slot::FLAGS.read(player);
    object_slot::FLAGS.write(player, flags & !PLAYER_ATTACHED_BIT);
    cpu.z.set(flags & PLAYER_ATTACHED_BIT == 0);
}

pub fn player_idle_update(cpu: &Cpu) -> Next {
    cpu.sync(0x016E6A)?;

    let player = cpu.a[0].long();
    let attach = OBJECT_ATTACH_STATE.read();
    cpu.flags_move(attach);
    if attach == ATTACH_FREE {
        cpu.charge(112 + 84);
        if has_input_or_motion(cpu) {
            cpu.sync(0x016E9E)?;
            clear_idle_timer_and_action(cpu);
            cpu.charge(112 + 112 + 112);
            return cpu.rts();
        }

        cpu.sync(0x016E8E)?;
        let timer = player_object_layout::IDLE_TIMER.read(player);
        cpu.z.set(timer & IDLE_TIMER_DONE == 0);
        if timer & IDLE_TIMER_DONE == 0 {
            increment_idle_timer(cpu);
            cpu.charge(112 + 84 + 112 + 112);
            return cpu.rts();
        }
        cpu.charge(112 + 70 + 140);
        if set_action_pending(cpu) {
            cpu.charge(70 + 112);
            return cpu.rts();
        }
        cpu.charge(56);

        cpu.sync(0x016EB4)?;
        reset_animation_and_detach(cpu);
        let level = read_byte(LEVEL_DATA_INDEX.address);
        let idle_action = level.wrapping_add(5);
        cpu.flags_add(level, 5);
        cpu.d[0].set_byte(idle_action);
        let action = player_object_layout::IDLE_ACTION.read(player) | idle_action;
        player_object_layout::IDLE_ACTION.write(player, action);
        cpu.flags_move(action);
        cpu.charge(4 * 112 + 140 + 84 + 28 + 112 + 112);
        return cpu.rts();
    }

    cpu.charge(112 + 70);
    cpu.sync(0x016ED6)?;
    let attach = OBJECT_ATTACH_STATE.read();
    if attach == ATTACH_RELEASE_HELD {
        object_slot::STATE.write(player, STATE_HOLD);
        cpu.flags_move(STATE_HOLD);
        cpu.charge(140 + 70 + 112 + 112);
        return cpu.rts();
    }
    if attach == ATTACH_RELEASE_THROWN {
        object_slot::STATE.write(player, STATE_THROW);
        cpu.flags_move(STATE_THROW);
        cpu.charge(140 + 84 + 140 + 70 + 112 + 112);
        return cpu.rts();
    }

    cpu.charge(2 * (140 + 84));
    if !has_input_or_motion(cpu) {
        cpu.sync(0x016F08)?;
        let state = OBJECT_ATTACH_STATE.read();
        OBJECT_ATTACH_STATE.write(state & !PENDING_BIT);
        cpu.z.set(state & PENDING_BIT == 0);
        cpu.charge(168);
        if state & PENDING_BIT != 0 {
            cpu.charge(70);
        } else {
            cpu.charge(56);
            let timer = player_object_layout::IDLE_TIMER.read(player);
            cpu.z.set(timer & HELD_TIMER_DONE == 0);
            if timer & HELD_TIMER_DONE == 0 {
                increment_idle_timer(cpu);
                cpu.charge(112 + 84 + 112 + 112);
                return cpu.rts();
            }
            cpu.charge(112 + 70);

            cpu.sync(0x016F42)?;
            if set_action_pending(cpu) {
                cpu.charge(140 + 70 + 112);
                return cpu.rts();
            }
            reset_animation_and_detach(cpu);
            let action = player_object_layout::IDLE_ACTION.read(player);
            player_object_layout::IDLE_ACTION.write(player, action.wrapping_add(3));
            cpu.flags_add(action, 3);
            cpu.charge(140 + 56 + 4 * 112 + 140 + 112 + 112);
            return cpu.rts();
        }
    }

    cpu.sync(0x016F22)?;
    clear_idle_timer_and_action(cpu);
    let attach = OBJECT_ATTACH_STATE.read();
    if attach == ATTACH_THROW {
        OBJECT_ATTACH_STATE.write(ATTACH_THROWN);
        cpu.flags_move(ATTACH_THROWN);
        cpu.charge(112 + 112 + 140 + 56 + 140 + 112);
    } else {
        cpu.flags_cmp(attach, ATTACH_THROW);
        cpu.charge(112 + 112 + 140 + 70 + 112);
    }
    cpu.rts()
}
