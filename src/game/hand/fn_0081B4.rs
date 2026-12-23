use crate::prelude::*;

const GAME_MODE_DEMO: u16 = 0x4C;

pub fn demo_input_reset(cpu: &Cpu) -> Next {
    cpu.sync(0x0081B4)?;

    DEMO_INPUT_OFFSET.write(0);
    DEMO_INPUT_TIMER.write(0);
    let mode = GAME_MODE.read();
    cpu.flags_cmp(mode, GAME_MODE_DEMO);
    if mode != GAME_MODE_DEMO {
        cpu.charge(112 + 112 + 112 + 70 + 112);
        return cpu.rts();
    }

    let mut script_table = DEMO_INPUT_SCRIPT_TABLE;
    let pal = IS_PAL.read();
    cpu.flags_move(pal);
    cpu.charge(112 + 112 + 112 + 56 + 56 + 84);
    if pal != 0 {
        script_table = PAL_DEMO_INPUT_SCRIPT_TABLE;
        cpu.charge(56 + 56);
    } else {
        cpu.charge(70);
    }
    cpu.a[1].set_long(script_table);

    cpu.sync(0x0081D6)?;
    let entry_offset = u32::from(u16::from(SCENE_SELECT_INDEX.read()) << 2);
    cpu.d[0].set_long(entry_offset);
    // lsl.w #2 of a zero-extended byte shifts out bit 14, always 0, into X.
    cpu.x.set(false);
    let script = read_long(script_table + entry_offset);
    cpu.a[1].set_long(script);
    let first_delay = demo_input_record::FRAMES.read(script);
    DEMO_INPUT_TIMER.write(first_delay);
    cpu.flags_move(first_delay);
    cpu.charge(28 + 84 + 70 + 126 + 140 + 112);
    cpu.rts()
}
