use crate::prelude::*;

const DOUBLE_COUNTDOWN_BIT: u8 = 0x01;
const VELOCITY_SHIFT: u32 = 8;
const DEPTH_BIAS: u16 = 0x80;
const PROJECTION_SCALE: u32 = 0x40_0000;
const SCREEN_CENTRE_X: u16 = 0xA0;
const SCREEN_CENTRE_Y: u16 = 0x70;
const DEPTH_FRAME_SHIFT: u32 = 6;
const LAST_FRAME: u16 = 7;

fn count_down_lifetime(cpu: &Cpu, particle: u32) -> u16 {
    let lifetime = perspective_particle::LIFETIME.read(particle);
    let left = lifetime.wrapping_sub(1);
    perspective_particle::LIFETIME.write(particle, left);
    cpu.flags_sub(lifetime, 1);
    left
}

fn velocity_step(velocity: u16) -> u32 {
    sign_extended(velocity) << VELOCITY_SHIFT
}

fn scaled(position: u16, scale: u16) -> u32 {
    (i32::from(position as i16) * i32::from(scale as i16)) as u32
}

/// Doubles the 16.16 number, and swaps its words so that the whole part is the low one.
fn doubled_and_swapped(value: u32) -> u32 {
    (value << 1).rotate_left(16)
}

pub fn perspective_particle_update(cpu: &Cpu) -> Next {
    cpu.sync(0x061D8C)?;

    let particle = cpu.a[0].long();
    if object_slot::FLAGS.read(particle) & DOUBLE_COUNTDOWN_BIT != 0 {
        count_down_lifetime(cpu, particle);
        cpu.charge(112 + 56 + 112);
    } else {
        cpu.z.set(true);
        cpu.charge(112 + 70);
    }

    cpu.sync(0x061D98)?;
    if (count_down_lifetime(cpu, particle) as i16) < 0 {
        let count = LEVEL_SCENE_PARTICLE_COUNT.read();
        LEVEL_SCENE_PARTICLE_COUNT.write(count.wrapping_sub(1));
        cpu.flags_sub(count, 1);
        cpu.charge(112 + 70 + 112 + 84);
        return cpu.jump(OBJECT_FREE, 0x061E14);
    }
    let velocity_depth = perspective_particle::VELOCITY_DEPTH.read(particle);
    let step_x = velocity_step(perspective_particle::VELOCITY_X.read(particle));
    let step_y = velocity_step(perspective_particle::VELOCITY_Y.read(particle));
    let step_depth = velocity_step(velocity_depth);
    cpu.d[1].set_long(step_x);
    cpu.d[2].set_long(step_y);
    cpu.d[3].set_long(step_depth);
    cpu.flags_move(step_depth);
    // asl.l #8 of a sign-extended word shifts out a copy of the sign into C and X and never changes the sign, so V stays clear.
    cpu.c.set((velocity_depth as i16) < 0);
    cpu.x.set((velocity_depth as i16) < 0);
    cpu.charge(112 + 84 + 112 + 84 + 28 + 28 + 28 + 56 + 112 + 56 + 112 + 56 + 112);

    cpu.sync(0x061DB2)?;
    let x = perspective_particle::X.read(particle);
    let y = perspective_particle::Y.read(particle);
    let depth = perspective_particle::DEPTH.read(particle);
    cpu.refresh_skip(168);
    let moved_x = x.wrapping_add(step_x);
    let moved_y = y.wrapping_add(step_y);
    let moved_depth = depth.wrapping_add(step_depth);
    perspective_particle::X.write(particle, moved_x);
    perspective_particle::Y.write(particle, moved_y);
    perspective_particle::DEPTH.write(particle, moved_depth);
    cpu.refresh_skip(112 + 168 + 56 + 56 + 56 + 168);
    cpu.d[4].set_long(moved_x.rotate_left(16));
    cpu.d[5].set_long(moved_y.rotate_left(16));
    cpu.d[6].set_long(moved_depth.rotate_left(16));
    let whole_depth = (moved_depth >> 16) as u16;
    // X is the carry out of add.l d3,d6; swap and tst leave it.
    cpu.flags_add(depth, step_depth);
    cpu.flags_move(whole_depth);
    cpu.charge(112 + 168 + 56 + 56 + 56 + 84 + 168 + 28 + 28 + 28 + 28);
    if whole_depth as i16 <= 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(56);

    cpu.sync(0x061DCE)?;
    let divisor = whole_depth + DEPTH_BIAS;
    cpu.d[6].set_word(divisor);
    let divide = divu_cycles(PROJECTION_SCALE, divisor);
    let scale = (PROJECTION_SCALE / u32::from(divisor)) as u16;
    let remainder = PROJECTION_SCALE % u32::from(divisor);
    cpu.d[7].set_long(u32::from(scale) | remainder << 16);
    cpu.flags_move(scale);
    // X is the carry out of addi.w #$80, which a positive depth never has; divu leaves it.
    cpu.x.set(false);
    cpu.refresh_skip(56 + 84 + 7 * divide);
    cpu.charge(56 + 84 + 7 * divide);

    cpu.sync(0x061DDA)?;
    cpu.d[4].set_long(scaled(cpu.d[4].word(), scale));
    cpu.d[5].set_long(scaled(cpu.d[5].word(), scale));
    cpu.flags_move(cpu.d[5].long());
    let extra = muls_extra_cycles(scale);
    cpu.charge(266 + 7 * extra + 266 + 7 * extra);

    cpu.sync(0x061DDE)?;
    cpu.d[4].set_long(doubled_and_swapped(cpu.d[4].long()));
    cpu.d[5].set_long(doubled_and_swapped(cpu.d[5].long()));
    cpu.d[4].set_word(cpu.d[4].word().wrapping_add(SCREEN_CENTRE_X));
    cpu.d[5].set_word(cpu.d[5].word().wrapping_add(SCREEN_CENTRE_Y));
    level_object::X.write(particle, cpu.d[4].word());
    level_object::Y.write(particle, cpu.d[5].word());

    let frame = whole_depth >> DEPTH_FRAME_SHIFT;
    // asr.w #6 leaves the last bit shifted out in X.
    cpu.x.set(whole_depth >> (DEPTH_FRAME_SHIFT - 1) & 1 != 0);
    cpu.charge(56 + 56 + 28 + 28 + 56 + 56 + 84 + 84 + 56 + 42 + 84 + 56);
    if frame < LAST_FRAME {
        cpu.d[6].set_word(frame);
        cpu.charge(70);
    } else {
        cpu.d[6].set_long(u32::from(LAST_FRAME));
        cpu.charge(56 + 28);
    }
    let shown_frame = cpu.d[6].byte();
    object_slot::FRAME.write(particle, shown_frame);
    cpu.flags_move(shown_frame);
    cpu.charge(84 + 84);
    cpu.jump(OBJECT_DRAW_LIST_ADD, 0x061E08)
}
