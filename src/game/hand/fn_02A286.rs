use crate::prelude::*;

const PATROL_SPEED: u16 = 0x0180;
const CHASE_FRAME_BIT: u8 = 0x08;
const CHASE_RANGE: u16 = 0x40;
const FACING_RIGHT_BIT: u8 = 0x80;

fn keeps_right(cpu: &Cpu, object: u32, x: u16) -> bool {
    let limit = patrol_object::X_MAX.read(object);
    cpu.flags_cmp(x, limit);
    cpu.charge(84);
    if (x as i16) < limit as i16 {
        cpu.charge(70);
        return true;
    }
    cpu.charge(56 + 70);
    false
}

fn keeps_left(cpu: &Cpu, object: u32, x: u16) -> bool {
    let limit = patrol_object::X_MIN.read(object);
    cpu.flags_cmp(x, limit);
    cpu.charge(84);
    if x as i16 > limit as i16 {
        cpu.charge(70);
        return true;
    }
    cpu.charge(56 + 70);
    false
}

fn patrol_heads_right(cpu: &Cpu, object: u32) -> bool {
    let x = level_object::X.read(object);
    cpu.d[0].set_word(x);
    cpu.charge(84 + 112);
    if object_slot::FLAGS.read(object) & FACING_RIGHT_BIT != 0 {
        cpu.charge(56);
        return keeps_right(cpu, object, x);
    }
    cpu.charge(70);
    !keeps_left(cpu, object, x)
}

pub fn patrol_or_chase_player_x(cpu: &Cpu) -> Next {
    cpu.sync(0x02A286)?;

    let object = cpu.a[0].long();
    cpu.d[1].set_word(PATROL_SPEED);
    cpu.charge(56 + 112);
    let heads_right =
        if frame_counter_layout::LOW_BYTE.read(FRAME_COUNTER.address) & CHASE_FRAME_BIT == 0 {
            cpu.z.set(true);
            cpu.charge(70);
            patrol_heads_right(cpu, object)
        } else {
            // lea of an absolute short address sign-extends it, so a1 carries the high byte.
            cpu.a[1].set_long(short_address(PLAYER_OBJECT));
            let x = level_object::X.read(object);
            cpu.d[0].set_word(x);
            let mut player_x = player_object_layout::X.read(cpu.a[1].long());
            let mut gap = x.wrapping_sub(player_x);
            cpu.flags_sub(x, player_x);
            cpu.charge(56 + 56 + 84 + 28 + 84);
            if x as i16 > player_x as i16 {
                cpu.charge(70);
            } else {
                let negated = gap.wrapping_neg();
                cpu.flags_sub(0, gap);
                gap = negated;
                cpu.charge(56 + 28);
            }
            cpu.d[2].set_word(gap);

            cpu.sync(0x02A2A4)?;
            cpu.flags_cmp(gap, CHASE_RANGE);
            cpu.charge(56);
            if gap as i16 > CHASE_RANGE as i16 {
                cpu.charge(70);
                patrol_heads_right(cpu, object)
            } else {
                player_x = player_object_layout::X.read(cpu.a[1].long());
                cpu.flags_cmp(x, player_x);
                cpu.charge(56 + 84);
                if (x as i16) < player_x as i16 {
                    cpu.charge(70);
                    keeps_right(cpu, object, x)
                } else {
                    cpu.charge(56 + 70);
                    !keeps_left(cpu, object, x)
                }
            }
        };

    let flags = object_slot::FLAGS.read(object);
    if heads_right {
        object_slot::VELOCITY_X.write(object, PATROL_SPEED);
        object_slot::FLAGS.write(object, flags | FACING_RIGHT_BIT);
        cpu.flags_move(PATROL_SPEED);
        cpu.z.set(flags & FACING_RIGHT_BIT == 0);
        cpu.charge(84 + 140 + 112);
        return cpu.rts();
    }
    let speed = PATROL_SPEED.wrapping_neg();
    cpu.d[1].set_word(speed);
    // neg.w of the nonzero speed always sets X.
    cpu.x.set(true);
    object_slot::VELOCITY_X.write(object, speed);
    object_slot::FLAGS.write(object, flags & !FACING_RIGHT_BIT);
    cpu.flags_move(speed);
    cpu.z.set(flags & FACING_RIGHT_BIT == 0);
    cpu.charge(28 + 84 + 140 + 112);
    cpu.rts()
}
