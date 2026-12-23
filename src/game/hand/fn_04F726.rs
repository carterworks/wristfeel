use crate::prelude::*;

const NEXT_ROUTINE: u16 = 0x01FC;
const NEXT_LAYER: u8 = 1;
const OWN_FRAME: u8 = 3;

pub fn object_init_next_as_routine_1fc(cpu: &Cpu) -> Next {
    cpu.sync(0x04F726)?;

    let object = cpu.a[0].long();
    let next = sign_extended(object_slot::NEXT.read(object));
    object_slot::ROUTINE.write(next, NEXT_ROUTINE);
    object_slot::SCRIPT.write(next, ROUTINE_1FC_SPRITE_SCRIPT);
    object_slot::TILE_BASE.write(next, object_slot::TILE_BASE.read(object));
    object_slot::LAYER.write(next, NEXT_LAYER);
    object_slot::FRAME.write(object, OWN_FRAME);
    cpu.a[1].set_long(next);
    cpu.flags_move(OWN_FRAME);

    cpu.charge(84 + 84 + 168 + 140 + 112 + 112 + 112);
    cpu.rts()
}
