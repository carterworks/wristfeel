use crate::prelude::*;

const FOLLOWER_ROUTINE: u16 = 0x04EC;
const FOLLOWER_SIGNALS: u16 = 0x0101;

pub fn object_chain_init_follower(cpu: &Cpu) -> Next {
    cpu.sync(0x034878)?;

    let leader = cpu.a[0].long();
    let follower = cpu.a[1].long();
    object_slot::ROUTINE.write(follower, FOLLOWER_ROUTINE);
    object_slot::SPRITE_RECORD.write(follower, object_slot::NEXT.read(leader));
    level_object::SUBSTATE.write(follower, cpu.d[7].byte());
    object_slot::SIGNAL_FLAGS.write(follower, FOLLOWER_SIGNALS);
    cpu.flags_move(FOLLOWER_SIGNALS);

    cpu.charge(84 + 140 + 84 + 112 + 112);
    cpu.rts()
}
