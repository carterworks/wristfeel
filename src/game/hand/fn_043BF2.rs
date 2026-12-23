use crate::prelude::*;

const TILE_BASE_STEP: u16 = 0x4000;
const DRAW_SKIP_BIT: u8 = 0x02;
const SIGNALLED_LAYER: u8 = 4;
const STATUS_SIGNALLED_BIT: u8 = 0x40;
const BOTH_SIGNALS: u16 = 0x0101;
const SIGNALLED_SCORE_INDEX: u16 = 1;

pub fn object_load_signalled_script(cpu: &Cpu) -> Next {
    cpu.sync(0x043BF2)?;

    let object = cpu.a[0].long();
    object_slot::SCRIPT.write(object, SIGNALLED_OBJECT_SPRITE_SCRIPT);
    let tile_base = object_slot::TILE_BASE.read(object);
    let moved_tile_base = tile_base.wrapping_add(TILE_BASE_STEP);
    object_slot::TILE_BASE.write(object, moved_tile_base);
    object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) & !DRAW_SKIP_BIT);
    object_slot::LAYER.write(object, SIGNALLED_LAYER);
    let frame = object_slot::FRAME.read(object);
    level_object::SUBSTATE.write(object, frame);
    // X stays from the addi.w on the tile base; each move sets the rest.
    cpu.flags_add(tile_base, TILE_BASE_STEP);
    cpu.flags_move(frame);
    cpu.charge(168 + 140 + 140 + 112 + 140);

    cpu.sync(0x043C12)?;
    object_slot::FRAME.write(object, 0);
    object_slot::TIMER.write(object, 0);
    let status = read_byte(object_slot::STATUS.of(object));
    write_byte(
        object_slot::STATUS.of(object),
        status | STATUS_SIGNALLED_BIT,
    );
    object_slot::SIGNAL_FLAGS.write(object, BOTH_SIGNALS);
    state_timer_object::SCORE_INDEX.write(object, SIGNALLED_SCORE_INDEX);
    cpu.flags_move(SIGNALLED_SCORE_INDEX);
    cpu.charge(112 + 112 + 140 + 112 + 112 + 84);
    cpu.jump(OBJECT_STOP_MOTION, 0x043C30)
}
