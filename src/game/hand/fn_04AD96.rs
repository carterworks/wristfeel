use crate::prelude::*;

const ROUTINE_1E4: u16 = 0x1E4;
const TILE_BASE: u16 = 0x640E;
const LAYER: u8 = 5;
const FIRST_FRAME: u8 = 6;
const STATUS_BIT_6: u8 = 0x40;
const FLAGS_BIT_5: u8 = 0x20;

pub fn object_init_routine_1e4(cpu: &Cpu) -> Next {
    cpu.sync(0x04AD96)?;

    let object = cpu.a[1].long();
    object_slot::ROUTINE.write(object, ROUTINE_1E4);
    object_slot::SCRIPT.write(object, ROUTINE_1E4_SPRITE_SCRIPT);
    object_slot::TILE_BASE.write(object, TILE_BASE);
    object_slot::LAYER.write(object, LAYER);
    object_slot::FRAME.write(object, FIRST_FRAME);
    let facing_word = cpu.d[5].word();
    write_word(object_slot::FACING.of(object), facing_word);
    cpu.flags_move(facing_word);

    let status_high = read_byte(object_slot::STATUS.of(object));
    write_byte(object_slot::STATUS.of(object), status_high | STATUS_BIT_6);
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags | FLAGS_BIT_5);
    // Z is the bit test of the last bset, made before bit 5 is set.
    cpu.z.set(flags & FLAGS_BIT_5 == 0);

    cpu.charge(84 + 168 + 112 + 112 + 112 + 84 + 140 + 140 + 112);
    cpu.rts()
}
