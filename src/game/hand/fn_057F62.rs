use crate::prelude::*;

const START_BUTTON: u8 = 0x80;
const STATE_STEP: u8 = 4;
const DROP_VELOCITY: u16 = 0x400;
const CLEARED_WORDS: u32 = 0x30;
const STEPS: u16 = 0x0F;
const TIMER_RAN_OUT: u8 = 0xFF;

pub fn level_scene_object_skip_on_start(cpu: &Cpu) -> Next {
    cpu.sync(0x057F62)?;
    let object = cpu.a[0].long();
    let timer = level_scene_object::TIMER.read(object);
    let remaining = timer.wrapping_sub(1);
    level_scene_object::TIMER.write(object, remaining);
    // subq sets X like C
    cpu.x.set(timer == 0);
    if remaining & 0x8000 != 0 {
        object_pair_position_layout::FLAG.write(OBJECT_PAIR_POSITION.address, TIMER_RAN_OUT);
        cpu.flags_move(TIMER_RAN_OUT);
        cpu.charge(70 + 112 + 70 + 112 + 112);
        return cpu.rts();
    }
    let held = pad_state_bytes::HELD.read(PAD1_STATE.address);
    if held & START_BUTTON == 0 {
        cpu.flags_sub(timer, 1);
        cpu.z.set(true);
        cpu.charge(70 + 112 + 56 + 112 + 56 + 112);
        return cpu.rts();
    }

    let state = read_byte(object_slot::STATE.of(object));
    write_byte(
        object_slot::STATE.of(object),
        state.wrapping_add(STATE_STEP),
    );
    LEVEL_SCENE_DISMISS_FLAG.write(0);
    object_slot::VELOCITY_Y.write(object, DROP_VELOCITY);
    cpu.d[0].set_long(0);
    cpu.a[2].set_long(short_address(PALETTE_SAVED_COPY));
    cpu.d[7].set_long(CLEARED_WORDS - 1);
    cpu.flags_move(CLEARED_WORDS - 1);
    // addq.b is the last instruction before the loop that sets X
    cpu.x
        .set((u16::from(state) + u16::from(STATE_STEP)) >> 8 != 0);
    cpu.charge(70 + 112 + 56 + 112 + 70 + 112 + 112 + 112 + 28 + 56 + 28);

    loop {
        cpu.sync(0x05809A)?;
        write_word(cpu.a[2].long(), cpu.d[0].word());
        cpu.a[2].advance(2);
        cpu.flags_move(cpu.d[0].word());
        let count = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(count);
        if count == 0xFFFF {
            cpu.charge(56 + 98);
            break;
        }
        cpu.charge(56 + 70);
    }

    level_scene_object::STEPS_LEFT.write(cpu.a[0].long(), STEPS);
    level_scene_object::TIMER.write(cpu.a[0].long(), 0);
    cpu.flags_move(0u16);
    cpu.charge(112 + 112 + 112);
    cpu.rts()
}
