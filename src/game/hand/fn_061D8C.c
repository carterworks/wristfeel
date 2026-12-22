#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DOUBLE_COUNTDOWN_BIT 0x01
#define VELOCITY_SHIFT 8
#define DEPTH_BIAS 0x80
#define PROJECTION_SCALE 0x400000
#define SCREEN_CENTRE_X 0xA0
#define SCREEN_CENTRE_Y 0x70
#define DEPTH_FRAME_SHIFT 6
#define LAST_FRAME 7

static uint32_t swap_words(uint32_t value)
{
  return (value << 16) | (value >> 16);
}

void hand_061D8C(struct cpu *c)
{
  SYNC(0x061D8C);

  uint32_t particle = c->a[0];
  uint8_t flags = object_slot_flags_read(particle);
  c->z = (uint8_t)((flags & DOUBLE_COUNTDOWN_BIT) == 0);
  if (flags & DOUBLE_COUNTDOWN_BIT) {
    uint16_t lifetime = perspective_particle_lifetime_read(particle);
    uint16_t counted = (uint16_t)(lifetime - 1);
    perspective_particle_lifetime_write(particle, counted);
    m68k_flags_sub16(c, 1, lifetime, counted);
    CHARGE(112 + 56 + 112);
  } else {
    CHARGE(112 + 70);
  }

  SYNC(0x061D98);
  uint16_t lifetime = perspective_particle_lifetime_read(particle);
  uint16_t counted = (uint16_t)(lifetime - 1);
  perspective_particle_lifetime_write(particle, counted);
  m68k_flags_sub16(c, 1, lifetime, counted);
  if ((int16_t)counted < 0) {
    uint8_t count = level_scene_particle_count_read();
    uint8_t remaining = (uint8_t)(count - 1);
    level_scene_particle_count_write(remaining);
    m68k_flags_sub8(c, 1, count, remaining);
    CHARGE(112 + 70 + 112 + 84);
    m68k_jump_to(c, 0x0053B4, 0x061E14);
    return;
  }
  uint32_t step_x = (uint32_t)(int32_t)(int16_t)perspective_particle_velocity_x_read(particle);
  uint32_t step_y = (uint32_t)(int32_t)(int16_t)perspective_particle_velocity_y_read(particle);
  uint32_t step_depth = (uint32_t)(int32_t)(int16_t)perspective_particle_velocity_depth_read(particle);
  c->d[1] = step_x << VELOCITY_SHIFT;
  c->d[2] = step_y << VELOCITY_SHIFT;
  c->d[3] = step_depth << VELOCITY_SHIFT;
  m68k_flags_logic32(c, c->d[3]);
  /* asl.l #8 of a sign-extended word shifts out a copy of the sign into C and X and never changes the sign, so V stays clear. */
  uint8_t depth_sign = (uint8_t)((step_depth >> 24) & 1u);
  c->c = depth_sign;
  c->x = depth_sign;
  CHARGE(112 + 84 + 112 + 84 + 28 + 28 + 28 + 56 + 112 + 56 + 112 + 56 + 112);

  SYNC(0x061DB2);
  uint32_t x = perspective_particle_x_read(particle);
  uint32_t y = perspective_particle_y_read(particle);
  uint32_t depth = perspective_particle_depth_read(particle);
  m68k_refresh_skip(c, 168);
  uint32_t moved_x = x + c->d[1];
  uint32_t moved_y = y + c->d[2];
  uint32_t moved_depth = depth + c->d[3];
  perspective_particle_x_write(particle, moved_x);
  perspective_particle_y_write(particle, moved_y);
  perspective_particle_depth_write(particle, moved_depth);
  m68k_refresh_skip(c, 112 + 168 + 56 + 56 + 56 + 168);
  c->d[4] = swap_words(moved_x);
  c->d[5] = swap_words(moved_y);
  c->d[6] = swap_words(moved_depth);
  uint16_t depth_whole = (uint16_t)(moved_depth >> 16);
  m68k_flags_logic16(c, depth_whole);
  /* X is the carry out of add.l d3,d6; swap and tst leave it. */
  c->x = (uint8_t)(((uint64_t)depth + c->d[3]) >> 32);
  if ((int16_t)depth_whole <= 0) {
    CHARGE(112 + 168 + 56 + 56 + 56 + 84 + 168 + 28 + 28 + 28 + 28 + 70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(112 + 168 + 56 + 56 + 56 + 84 + 168 + 28 + 28 + 28 + 28 + 56);

  SYNC(0x061DCE);
  uint16_t divisor = (uint16_t)(depth_whole + DEPTH_BIAS);
  c->d[6] = (c->d[6] & 0xFFFF0000u) | divisor;
  if (divisor == 0)
    m68k_divide_by_zero(c, 0x061DD8);
  unsigned divide = m68k_divu_cycles(PROJECTION_SCALE, divisor);
  uint16_t scale = (uint16_t)(PROJECTION_SCALE / divisor);
  c->d[7] = scale | ((uint32_t)(PROJECTION_SCALE % divisor) << 16);
  m68k_flags_move16(c, scale);
  /* X is the carry out of addi.w #$80; divu leaves it. */
  c->x = (uint8_t)(((uint32_t)depth_whole + DEPTH_BIAS) >> 16);
  m68k_refresh_skip(c, 56 + 84 + 7 * (int64_t)divide);
  CHARGE(56 + 84 + 7 * divide);

  SYNC(0x061DDA);
  uint32_t scaled_x = (uint32_t)((int32_t)(int16_t)c->d[4] * (int16_t)scale);
  uint32_t scaled_y = (uint32_t)((int32_t)(int16_t)c->d[5] * (int16_t)scale);
  c->d[4] = scaled_x;
  c->d[5] = scaled_y;
  m68k_flags_logic32(c, scaled_y);
  unsigned multiply = m68k_muls_extra_cycles(scale);
  CHARGE(266 + 7 * multiply + 266 + 7 * multiply);

  SYNC(0x061DDE);
  uint32_t projected_x = swap_words(scaled_x + scaled_x);
  uint32_t projected_y = swap_words(scaled_y + scaled_y);
  uint16_t screen_x = (uint16_t)(projected_x + SCREEN_CENTRE_X);
  uint16_t screen_y = (uint16_t)(projected_y + SCREEN_CENTRE_Y);
  c->d[4] = (projected_x & 0xFFFF0000u) | screen_x;
  c->d[5] = (projected_y & 0xFFFF0000u) | screen_y;
  level_object_x_write(particle, screen_x);
  level_object_y_write(particle, screen_y);

  int16_t frame = (int16_t)((int16_t)depth_whole >> DEPTH_FRAME_SHIFT);
  /* asr.w #6 leaves the last bit shifted out in X. */
  c->x = (uint8_t)((depth_whole >> (DEPTH_FRAME_SHIFT - 1)) & 1u);
  int clocks = 0;
  clocks += 56 + 56 + 28 + 28 + 56 + 56 + 84 + 84 + 56 + 42 + 84 + 56;
  if (frame < LAST_FRAME) {
    c->d[6] = (c->d[6] & 0xFFFF0000u) | (uint16_t)frame;
    clocks += 70;
  } else {
    frame = LAST_FRAME;
    c->d[6] = LAST_FRAME;
    clocks += 56 + 28;
  }
  object_slot_frame_write(particle, (uint8_t)frame);
  m68k_flags_move8(c, (uint8_t)frame);
  clocks += 84 + 84;
  CHARGE(clocks);
  m68k_jump_to(c, 0x005324, 0x061E08);
}
