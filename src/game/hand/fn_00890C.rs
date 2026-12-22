use crate::prelude::*;

const BOUNDS_ENTRY_SHIFT: u8 = 2;
const PAL_MASKED_SCENE_LIMIT: i8 = 0x28;
const PAL_KEEP_HEIGHT_SCENE_BITS: u32 = 0xA4100;
const PAL_HEIGHT_TRIM: u16 = 0x10;
const SCENE_TOP_MARGIN_A: u16 = 0x13;
const SCENE_LEFT_MARGIN: u16 = 0x14;
const SCENE_TOP_MARGIN_B: u16 = 0x2A;
const TOP_MARGIN: u16 = 0x10;
const LEFT_MARGIN: u16 = 0x60;
const PLANE_B_WIDTH: u16 = 0x6C0;
const PLANE_B_HEIGHT: u16 = 0x120;
const TALL_PLANE_B_SCENE: u16 = 0x08;
const TALL_PLANE_B_HEIGHT: u16 = 0x300;

pub fn level_scroll_state_init(cpu: &Cpu) -> Next {
    cpu.sync(0x00890C)?;
    let mut scene = u32::from(SCENE_ID.read());
    let entry = scene << BOUNDS_ENTRY_SHIFT;
    cpu.d[0].set_long(entry);
    cpu.d[1].set_word(scene as u16);
    cpu.a[2].set_long(SCENE_CAMERA_BOUNDS_TABLE);
    // lea ($F000).w sign-extends the short address
    cpu.a[1].set_long(short_address(CAMERA_MAX_X.address));
    write_word(CAMERA_MIN_X.address, 0);
    write_word(CAMERA_MIN_Y.address, 0);
    let bounds = SCENE_CAMERA_BOUNDS_TABLE + entry;
    write_word(
        CAMERA_MAX_X.address,
        scene_camera_bounds::MAX_X.read(bounds),
    );
    write_word(
        CAMERA_MAX_Y.address,
        scene_camera_bounds::MAX_Y.read(bounds),
    );
    let pal = IS_PAL.read();
    cpu.flags_move(pal);
    // lsl.l #2 of a byte shifts out a zero bit into X
    cpu.x.set(false);
    cpu.charge(28 + 84 + 28 + 84 + 84 + 56 + 112 + 112 + 154 + 154 + 84);
    if pal == 0 {
        cpu.charge(70);
    } else {
        cpu.charge(56);
        cpu.sync(0x00893E)?;

        scene = u32::from(SCENE_ID.read());
        cpu.d[2].set_long(scene);
        cpu.charge(28 + 84 + 56);
        let mut keeps_height: u32 = 0;
        if (scene as i8) < PAL_MASKED_SCENE_LIMIT {
            cpu.d[3].set_long(PAL_KEEP_HEIGHT_SCENE_BITS);
            keeps_height = PAL_KEEP_HEIGHT_SCENE_BITS >> (scene & 31) & 1;
            cpu.charge(56 + 84 + 42);
        } else {
            cpu.charge(70);
        }
        if keeps_height != 0 {
            // btst sets only Z, and the bit it found set leaves the move.l flags as they were
            cpu.flags_move(PAL_KEEP_HEIGHT_SCENE_BITS);
            cpu.charge(70);
        } else {
            if (scene as i8) < PAL_MASKED_SCENE_LIMIT {
                cpu.charge(56);
            }
            let height = read_word(CAMERA_MAX_Y.address);
            let trimmed = height.wrapping_sub(PAL_HEIGHT_TRIM);
            write_word(CAMERA_MAX_Y.address, trimmed);
            cpu.flags_sub(height, PAL_HEIGHT_TRIM);
            cpu.charge(140);
            if trimmed as i16 >= 0 {
                cpu.charge(70);
            } else {
                write_word(CAMERA_MAX_Y.address, 0);
                cpu.flags_move(0u16);
                cpu.charge(84 + 112);
            }
        }
    }
    cpu.sync(0x008964)?;

    let scene_word = cpu.d[1].word();
    if scene_word == SCENE_TOP_MARGIN_A {
        write_word(CAMERA_MIN_Y.address, TOP_MARGIN);
        cpu.charge(56 + 56 + 112);
    } else {
        cpu.charge(56 + 70);
    }
    if scene_word == SCENE_LEFT_MARGIN {
        write_word(CAMERA_MIN_X.address, LEFT_MARGIN);
        cpu.charge(56 + 56 + 112);
    } else {
        cpu.charge(56 + 70);
    }
    if scene_word == SCENE_TOP_MARGIN_B {
        write_word(CAMERA_MIN_Y.address, TOP_MARGIN);
        cpu.flags_move(TOP_MARGIN);
        cpu.charge(56 + 56 + 112);
    } else {
        cpu.flags_cmp(scene_word, SCENE_TOP_MARGIN_B);
        cpu.charge(56 + 70);
    }
    cpu.sync(0x008988)?;

    // lea ($F080).w sign-extends the short address
    cpu.a[1].set_long(short_address(PLANE_B_MAX_X.address));
    write_word(PLANE_B_MIN_X.address, 0);
    write_word(PLANE_B_MAX_X.address, PLANE_B_WIDTH);
    write_word(PLANE_B_MIN_Y.address, 0);
    write_word(PLANE_B_MAX_Y.address, PLANE_B_HEIGHT);
    let scene_word = cpu.d[1].word();
    cpu.charge(56 + 112 + 112 + 112 + 112 + 56);
    if scene_word == TALL_PLANE_B_SCENE {
        write_word(PLANE_B_MAX_Y.address, TALL_PLANE_B_HEIGHT);
        cpu.flags_move(TALL_PLANE_B_HEIGHT);
        cpu.charge(56 + 112);
    } else {
        cpu.flags_cmp(scene_word, TALL_PLANE_B_SCENE);
        cpu.charge(70);
    }
    cpu.charge(112);
    cpu.rts()
}
