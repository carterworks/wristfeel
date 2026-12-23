use crate::prelude::*;

const FOLLOWER_ROUTINE_STEP: u16 = 8;
const MIRRORED: u16 = 1;
const BOTH_SIGNALS: u16 = 0x0101;

pub fn follower_pair_attach_to_leader(cpu: &Cpu) -> Next {
    cpu.sync(0x037B36)?;

    let leader = cpu.a[0].long();
    let leader_routine = object_slot::ROUTINE.read(leader);
    let follower_routine = leader_routine.wrapping_add(FOLLOWER_ROUTINE_STEP);
    cpu.d[0].set_word(follower_routine);

    // movea.w: the link words become sign-extended addresses.
    let first = sign_extended(object_slot::NEXT.read(leader));
    object_slot::ROUTINE.write(first, follower_routine);
    follower_object::LEADER.write(first, leader as u16);
    follower_object::OFFSET_NEGATE.write(first, 0);
    object_slot::SIGNAL_FLAGS.write(first, BOTH_SIGNALS);

    let second = sign_extended(object_slot::NEXT.read(first));
    object_slot::ROUTINE.write(second, follower_routine);
    follower_object::LEADER.write(second, leader as u16);
    follower_object::OFFSET_NEGATE.write(second, MIRRORED);
    object_slot::SIGNAL_FLAGS.write(second, BOTH_SIGNALS);
    cpu.a[1].set_long(second);

    // X comes from the addq; the moves after it leave X alone.
    cpu.flags_add(leader_routine, FOLLOWER_ROUTINE_STEP);
    cpu.flags_move(BOTH_SIGNALS);
    cpu.charge(56 + 28 + 84 + 56 + 84 + 112 + 112 + 84 + 56 + 84 + 112 + 112 + 112);
    cpu.rts()
}
