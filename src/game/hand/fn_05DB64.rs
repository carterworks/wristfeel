use crate::prelude::*;

const FLAGS_BIT_3: u8 = 0x08;
const MIRROR_BIT: u8 = 0x80;
const TILE_BASE: u16 = 0x6680;
const LAYER: u8 = 3;
const ANIMATION: u16 = 8;
const FIRST_FRAME: u8 = 0;

pub fn level_object_slot_46_init_sprite(cpu: &Cpu) -> Next {
    cpu.sync(0x05DB64)?;

    let object = cpu.a[6].long();
    object_slot::SCRIPT.write(object, LEVEL_OBJECT_SLOT_46_SPRITE_SCRIPT);
    object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) | FLAGS_BIT_3);
    object_slot::TILE_BASE.write(object, TILE_BASE);
    object_slot::LAYER.write(object, LAYER);
    object_slot::ANIMATION.write(object, ANIMATION);
    object_slot::FRAME.write(object, FIRST_FRAME);
    let record = cpu.a[0].word();
    object_slot::SPRITE_RECORD.write(object, record);
    cpu.flags_move(record);

    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags | MIRROR_BIT);
    // Z is the bit test of the last bset, made before bit 7 is set.
    cpu.z.set(flags & MIRROR_BIT == 0);

    cpu.charge(168 + 140 + 112 + 112 + 112 + 112 + 84 + 140 + 112);
    cpu.rts()
}
