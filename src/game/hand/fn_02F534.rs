use crate::prelude::*;

const STARTED_BIT: u8 = 0x80;
const HIDDEN_BIT: u8 = 0x02;
const PRIORITY_BIT: u8 = 0x10;
const START_TILE_BASE: u16 = 0x6314;
const START_UNREAD_WORD: u16 = 0x15;
const CONTACT_PAIR_START: u16 = 0x7F7F;
const START_FRAME: u8 = 2;

pub fn routine_94_start(cpu: &Cpu) -> Next {
    cpu.sync(0x02F534)?;

    let object = cpu.a[0].long();
    let state = level_object::STATE.read(object);
    level_object::STATE.write(object, state | STARTED_BIT);
    cpu.z.set(state & STARTED_BIT == 0);
    if state & STARTED_BIT != 0 {
        cpu.charge(70 + 140 + 70 + 112);
        return cpu.rts();
    }
    object_slot::SCRIPT.write(object, ROUTINE_94_SPRITE_SCRIPT);
    object_slot::TILE_BASE.write(object, START_TILE_BASE);
    side_attached_object_layout::UNREAD_1.write(object, START_UNREAD_WORD);
    write_word(
        level_object::CONTACT_COUNTDOWN.of(object),
        CONTACT_PAIR_START,
    );
    cpu.flags_move(CONTACT_PAIR_START);
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags & !HIDDEN_BIT);
    cpu.z.set(flags & HIDDEN_BIT == 0);
    cpu.charge(70 + 140 + 56 + 168 + 112 + 112 + 112 + 140);

    cpu.sync(0x02F61A)?;

    let object = cpu.a[0].long();
    object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) | PRIORITY_BIT);
    let frame = object_slot::FRAME.read(object);
    cpu.d[0].set_long(u32::from(frame));
    object_slot::FRAME.write(object, START_FRAME);
    side_attached_object_layout::LEFT_SIDE.write(object, u16::from(frame));
    let object_word = object as u16;
    if frame != 0 {
        SIDE_PART_LEFT_OBJECT.write(object_word);
        cpu.charge(140 + 28 + 84 + 112 + 84 + 84 + 56 + 84 + 70 + 112);
    } else {
        SIDE_PART_RIGHT_OBJECT.write(object_word);
        cpu.charge(140 + 28 + 84 + 112 + 84 + 84 + 70 + 84 + 112);
    }
    cpu.flags_move(object_word);
    cpu.rts()
}
