use crate::prelude::*;

pub fn level_parameters_init(cpu: &Cpu) -> Next {
    cpu.sync(0x015DC8)?;

    LEVEL_EFFECT_MODE.write(0x06);
    LEVEL_EFFECT_SPEED.write(0x40);
    LEVEL_SCROLL_DELTA.write(0x0C00);
    cpu.flags_move(0x0C00_u16);
    cpu.charge(112 + 112 + 112);
    cpu.sync(0x015DDA)?;

    SCENE_START_TIMER.write(0);
    DMA_UPLOAD_A_INDEX.write(0xFF);
    DMA_UPLOAD_B_INDEX.write(0xFF);
    OBJECT_ANIM_PREVIOUS.write(0);
    LEVEL_END_STATE.write(0);
    LEVEL_SCRIPT_STATE.write(0);
    LEVEL_FROZEN.write(0);
    let pal = IS_PAL.read();
    cpu.flags_move(pal);

    if pal != 0 {
        cpu.charge(112 + 6 * 140 + 84 + 70);
        cpu.sync(0x015E56)?;

        LEVEL_BOUND_X_SPAN.write(0xC0);
        cpu.flags_move(0xC0_u16);
        cpu.charge(112);
        cpu.sync(0x015E5C)?;

        LEVEL_BOUND_Y_SPAN.write(0x30);
        LEVEL_BOUND_X_MAX.write(0x270);
        LEVEL_START_Y.write(0x200);
        LEVEL_BOUND_Y_MAX.write(0xE00);
        LEVEL_START_POSITION.write(0x0E06_0F00);
        LEVEL_BOUND_Y_OFFSET.write(0xFB80);
        let level = read_byte(LEVEL_DATA_INDEX.address);
        cpu.flags_cmp(level, 0x1A);
        if level == 0x1A {
            cpu.charge(112 + 112 + 140 + 112 + 196 + 112 + 112 + 70 + 112);
            return cpu.rts();
        }
        cpu.charge(112 + 112 + 140 + 112 + 196 + 112 + 112 + 56);
        cpu.sync(0x015E8E)?;

        let level = read_byte(LEVEL_DATA_INDEX.address);
        cpu.flags_cmp(level, 0x1B);
        if level == 0x1B {
            cpu.charge(112 + 70 + 112);
            return cpu.rts();
        }
        LEVEL_BOUND_Y_OFFSET.write(0xFC00);
        cpu.flags_move(0xFC00_u16);
        cpu.charge(112 + 56 + 112 + 112);
        return cpu.rts();
    }

    cpu.charge(112 + 6 * 140 + 84 + 56);
    cpu.sync(0x015E0E)?;

    LEVEL_BOUND_X_SPAN.write(0xC0);
    cpu.flags_move(0xC0_u16);
    cpu.charge(112);
    cpu.sync(0x015E14)?;

    LEVEL_BOUND_Y_SPAN.write(0x30);
    LEVEL_BOUND_X_MAX.write(0x200);
    LEVEL_START_Y.write(0x200);
    LEVEL_BOUND_Y_MAX.write(0xE00);
    LEVEL_START_POSITION.write(0x0C04_0D00);
    LEVEL_BOUND_Y_OFFSET.write(0xFB80);
    let level = read_byte(LEVEL_DATA_INDEX.address);
    cpu.flags_cmp(level, 0x1A);
    if level == 0x1A {
        cpu.charge(112 + 112 + 140 + 112 + 196 + 112 + 112 + 70 + 112);
        return cpu.rts();
    }
    cpu.charge(112 + 112 + 140 + 112 + 196 + 112 + 112 + 56);
    cpu.sync(0x015E46)?;

    let level = read_byte(LEVEL_DATA_INDEX.address);
    cpu.flags_cmp(level, 0x1B);
    if level == 0x1B {
        cpu.charge(112 + 70 + 112);
        return cpu.rts();
    }
    LEVEL_BOUND_Y_OFFSET.write(0xFC00);
    cpu.flags_move(0xFC00_u16);
    cpu.charge(112 + 56 + 112 + 112);
    cpu.rts()
}
