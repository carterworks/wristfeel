use crate::prelude::*;

const SEQUENCE_COMMAND_SHORT_ADDRESS: u32 = 0xE02B;
const FINAL_CUE: u8 = 0x1C;
const FINAL_SUBSTATE: u8 = 4;
const PATTERN_CUE: u8 = 1;
const PATTERN_STEP_MASK: u8 = 7;

pub fn routine_460_follow_music_cue(cpu: &Cpu) -> Next {
    cpu.sync(0x0303AE)?;
    let mut object = cpu.a[0].long();
    cpu.a[1].set_long(short_address(SEQUENCE_COMMAND_SHORT_ADDRESS));
    let cue = sound_state_layout::SEQUENCE_COMMAND_STATE.read(SOUND_STATE);
    cpu.d[0].set_long(u32::from(cue));
    cpu.flags_move(cue);
    if cue == 0 {
        cpu.charge(70 + 56 + 28 + 56 + 70 + 112);
        return cpu.rts();
    }
    sound_state_layout::SEQUENCE_COMMAND_STATE.write(SOUND_STATE, 0);
    cpu.flags_cmp(cue, FINAL_CUE);
    cpu.charge(70 + 56 + 28 + 56 + 56 + 84 + 56);
    if cue == FINAL_CUE {
        level_object::SUBSTATE.write(object, FINAL_SUBSTATE);
        cpu.charge(56 + 112);
    } else {
        cpu.charge(70);
    }
    let cue_index = u32::from(u16::from(cue).wrapping_sub(1));
    cpu.d[0].set_long(cue_index);
    let cue_value = read_byte(ROUTINE_460_CUE_VALUE_TABLE + cue_index);
    cpu.d[1].set_long(u32::from(cue_value));
    cpu.a[1].set_long(short_address(ROUTINE_460_CUE_PATTERN.address));
    cpu.flags_sub(u16::from(cue), 1);
    cpu.flags_cmp(u16::from(cue_value), u16::from(PATTERN_CUE));
    cpu.charge(28 + 28 + 98 + 56 + 56);
    if cue_value == PATTERN_CUE {
        cpu.charge(56);
        cpu.sync(0x03044A)?;
        object = cpu.a[0].long();
        routine_460_object::CUE_STARTED.write(object, 1);
        let step = routine_460_object::PATTERN_STEP.read(object);
        let step_index = step & PATTERN_STEP_MASK;
        let pattern_offset = read_byte(ROUTINE_460_PATTERN_OFFSET_TABLE + u32::from(step_index));
        let pattern = read_long(ROUTINE_460_PATTERN_TABLE + u32::from(pattern_offset));
        cpu.d[0].set_long(pattern);
        write_long(cpu.a[1].long(), pattern);
        let next_step = routine_460_object::PATTERN_STEP
            .read(object)
            .wrapping_add(1);
        routine_460_object::PATTERN_STEP.write(object, next_step);
        cpu.flags_add(next_step.wrapping_sub(1), 1);
        cpu.charge(112 + 84 + 56 + 98 + 126 + 84 + 112);
    } else {
        cpu.charge(70);
    }
    cpu.sync(0x030466)?;

    let object = cpu.a[0].long();
    let cue_pattern = cpu.a[1].long();
    routine_460_cue_pattern_layout::CUE_VALUE.write(cue_pattern, cpu.d[1].byte());
    let started = routine_460_object::CUE_STARTED.read(object);
    cpu.flags_move(started);
    if started != 0 {
        cpu.charge(84 + 84 + 70 + 112);
        return cpu.rts();
    }
    write_long(cue_pattern, 0);
    cpu.flags_move(0u32);
    cpu.charge(84 + 84 + 56 + 140 + 112);
    cpu.rts()
}
