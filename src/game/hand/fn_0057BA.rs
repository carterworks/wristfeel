use crate::prelude::*;

const NO_RESPAWN_BIT: u8 = 0x80;
const RESPAWN_READY: u16 = 0x0001;
const RESPAWN_PENDING: u16 = 0x0101;
const NEVER_RESPAWN: u16 = 0xFFFF;

fn absolute_distance(cpu: &Cpu, position: u16, centre: u16) -> u16 {
    let distance = position.wrapping_sub(centre);
    cpu.flags_sub(position, centre);
    if (distance as i16) < 0 {
        let negated = distance.wrapping_neg();
        cpu.flags_sub(0, distance);
        cpu.charge(56 + 28);
        return negated;
    }
    cpu.charge(70);
    distance
}

pub fn level_stream_mark_out_of_reach(cpu: &Cpu) -> Next {
    cpu.sync(0x0057BA)?;
    let record = cpu.a[4].long();
    cpu.d[0].set_word(level_stream_entry::SPAWN_STATE.read(cpu.a[3].long()));
    let reach_x = level_stream_record::REACH_X.read(record);
    cpu.charge(56 + 84 + 28);
    let distance_x = absolute_distance(cpu, cpu.d[4].word(), cpu.d[1].word());
    cpu.d[4].set_word(distance_x);
    cpu.d[6].set_word(reach_x);
    cpu.flags_cmp(distance_x, reach_x);
    cpu.charge(28);
    let mut out_of_reach = distance_x as i16 > reach_x as i16;
    if out_of_reach {
        cpu.charge(70);
    } else {
        cpu.charge(56 + 84 + 84 + 28);
        let reach_y = level_stream_record::REACH_Y.read(record);
        let distance_y =
            absolute_distance(cpu, level_stream_record::Y.read(record), cpu.d[2].word());
        cpu.d[5].set_word(distance_y);
        cpu.d[6].set_word(reach_y);
        cpu.flags_cmp(distance_y, reach_y);
        cpu.charge(28);
        out_of_reach = distance_y as i16 > reach_y as i16;
        if out_of_reach {
            cpu.charge(56);
        } else {
            cpu.charge(70);
        }
    }

    if out_of_reach {
        cpu.sync(0x0057DC)?;
        let spawn_state = cpu.d[0].word();
        cpu.flags_move(spawn_state);
        cpu.charge(28);
        if spawn_state == 0 {
            let flags = level_stream_record::FLAGS.read(cpu.a[4].long());
            cpu.flags_move(flags);
            cpu.charge(70 + 84);
            if flags & NO_RESPAWN_BIT == 0 {
                level_stream_entry::SPAWN_STATE.write(cpu.a[3].long(), RESPAWN_READY);
                cpu.flags_move(RESPAWN_READY);
                cpu.charge(56 + 84 + 112);
                return cpu.rts();
            }
            cpu.charge(70);
        } else if spawn_state as i16 > 0 {
            cpu.charge(56 + 70);
        } else {
            cpu.flags_cmp(spawn_state, NEVER_RESPAWN);
            cpu.charge(56 + 84 + 70 + 56);
            if spawn_state != NEVER_RESPAWN {
                level_stream_entry::SPAWN_STATE.write(cpu.a[3].long(), RESPAWN_PENDING);
                cpu.flags_move(RESPAWN_PENDING);
                cpu.charge(56 + 84 + 112);
                return cpu.rts();
            }
            cpu.charge(70);
        }
    }
    cpu.sync(0x0057E8)?;
    cpu.charge(112);
    cpu.rts()
}
