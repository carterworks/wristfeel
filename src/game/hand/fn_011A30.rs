use crate::prelude::*;

const PAUSED_BIT: u8 = 0x40;
const MOVING_UP_BIT: u8 = 0x80;
const MODE_BITS: u8 = 0xC0;
const PAUSE_COUNT_BITS: u8 = 0x3F;
const FRAME_SKIP_BIT: u8 = 0x02;
const MOVE_STEP: u32 = 0x0000_C000;
const TOP_LIMIT: u16 = 0x100;
const BOTTOM_LIMIT: u16 = 0x200;

pub fn scene_3_moving_y_bounce(cpu: &Cpu) -> Next {
    cpu.sync(0x011A30)?;

    let flags = LEVEL_SCRIPT_FLAGS.read();
    if flags & PAUSED_BIT != 0 {
        let mut mode = flags & MODE_BITS;
        let mut count = flags & PAUSE_COUNT_BITS;
        cpu.flags_move(count);
        cpu.charge(112 + 70 + 84 + 28 + 56 + 56 + 112);
        let frame_low = frame_counter_layout::LOW_BYTE.read(FRAME_COUNTER.address);
        if frame_low & FRAME_SKIP_BIT != 0 {
            cpu.charge(70);
        } else {
            let counted = count.wrapping_sub(1);
            cpu.flags_sub(count, 1);
            count = counted;
            cpu.charge(56 + 28);
            if counted != 0 {
                cpu.charge(70);
            } else {
                mode &= !PAUSED_BIT;
                cpu.charge(56 + 84);
            }
        }
        let updated = count | mode;
        cpu.d[1].set_byte(mode);
        cpu.d[0].set_byte(updated);
        LEVEL_SCRIPT_FLAGS.write(updated);
        cpu.flags_move(updated);
        cpu.charge(28 + 84 + 112);
        return cpu.rts();
    }

    cpu.d[3].set_long(MOVE_STEP);
    cpu.charge(112 + 56 + 84 + 112);
    if flags & MOVING_UP_BIT != 0 {
        cpu.d[3].set_long(MOVE_STEP.wrapping_neg());
        cpu.flags_sub(0, MOVE_STEP);
        cpu.charge(56 + 42);
    } else {
        cpu.flags_move(MOVE_STEP);
        cpu.z.set(true);
        cpu.charge(70);
    }

    cpu.sync(0x011A48)?;
    let position = SCENE_3_MOVING_Y_FIXED.read();
    let moved = position.wrapping_add(cpu.d[3].long());
    SCENE_3_MOVING_Y_FIXED.write(moved);
    cpu.flags_add(position, cpu.d[3].long());
    let y = read_word(SCENE_3_MOVING_Y_FIXED.address);
    cpu.d[0].set_word(y);
    write_word(GAMEPLAY_SHARED_VALUE.address, y);
    cpu.flags_cmp(y, TOP_LIMIT);
    cpu.charge(168 + 84 + 84 + 56);
    if y as i16 >= TOP_LIMIT as i16 {
        cpu.flags_cmp(y, BOTTOM_LIMIT);
        cpu.charge(56 + 56);
        if (y as i16) <= BOTTOM_LIMIT as i16 {
            cpu.charge(56 + 112);
            return cpu.rts();
        }
    }
    cpu.charge(70);
    let turned = LEVEL_SCRIPT_FLAGS.read() ^ MOVING_UP_BIT | PAUSED_BIT | PAUSE_COUNT_BITS;
    LEVEL_SCRIPT_FLAGS.write(LEVEL_SCRIPT_FLAGS.read() ^ MOVING_UP_BIT);
    LEVEL_SCRIPT_FLAGS.write(LEVEL_SCRIPT_FLAGS.read() | PAUSED_BIT);
    LEVEL_SCRIPT_FLAGS.write(turned);
    cpu.flags_move(turned);
    cpu.charge(140 + 140 + 140 + 112);
    cpu.rts()
}
