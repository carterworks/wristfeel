#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define AIRBORNE_BIT 0x02
#define FRICTION_STEP 0x20
#define PAN_STEP 4

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

static void swap_d0_d2(struct cpu *c)
{
  uint32_t held = c->d[0];
  c->d[0] = c->d[2];
  c->d[2] = held;
}

void hand_01AE8E(struct cpu *c)
{
  SYNC(0x01AE8E);

  uint32_t player = c->a[0];
  int airborne = (player_object_layout_motion_flags_read(player) & AIRBORNE_BIT) != 0;
  c->z = (uint8_t)!airborne;
  if (airborne) {
    CHARGE(112 + 70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(112 + 56);

  SYNC(0x01AE96);
  uint16_t pan_mode = level_pan_mode_read();
  m68k_flags_move16(c, pan_mode);
  CHARGE(112);
  if (pan_mode == 0) {
    uint16_t velocity = object_slot_velocity_x_read(player);
    m68k_flags_move16(c, velocity);
    CHARGE(56 + 84);
    if (velocity == 0) {
      CHARGE(70 + 112);
      m68k_rts(c);
      return;
    }
    uint16_t slowed;
    int crossed;
    if ((int16_t)velocity < 0) {
      slowed = (uint16_t)(velocity + FRICTION_STEP);
      m68k_flags_add16(c, FRICTION_STEP, velocity, slowed);
      crossed = (int16_t)slowed >= 0;
      CHARGE(56 + 70 + 140);
    } else {
      slowed = (uint16_t)(velocity - FRICTION_STEP);
      m68k_flags_sub16(c, FRICTION_STEP, velocity, slowed);
      crossed = (int16_t)slowed < 0;
      CHARGE(56 + 56 + 140);
    }
    object_slot_velocity_x_write(player, slowed);
    if (!crossed) {
      CHARGE(70 + 112);
      m68k_rts(c);
      return;
    }
    object_slot_velocity_x_write(player, 0);
    m68k_flags_move16(c, 0);
    CHARGE(56 + 112 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t velocity = object_slot_velocity_x_read(player);
  c->d[0] = with_low_word(c->d[0], velocity);
  uint16_t pan_speed = level_pan_speed_read();
  c->d[2] = with_low_word(c->d[2], pan_speed);
  m68k_flags_move16(c, pan_speed);
  CHARGE(70 + 84 + 112);
  if (pan_speed == 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(56);
  if ((int16_t)pan_speed < 0) {
    uint16_t stepped = (uint16_t)(velocity - PAN_STEP);
    m68k_flags_sub16(c, PAN_STEP, velocity, stepped);
    c->d[0] = with_low_word(c->d[0], stepped);
    m68k_flags_cmp16(c, pan_speed, stepped, (uint16_t)(stepped - pan_speed));
    CHARGE(70 + 28 + 28);
    if ((int16_t)stepped > (int16_t)pan_speed) {
      CHARGE(70);
    } else {
      swap_d0_d2(c);
      CHARGE(56 + 42);
    }
  } else {
    uint16_t stepped = (uint16_t)(velocity + PAN_STEP);
    m68k_flags_add16(c, PAN_STEP, velocity, stepped);
    c->d[0] = with_low_word(c->d[0], stepped);
    m68k_flags_cmp16(c, pan_speed, stepped, (uint16_t)(stepped - pan_speed));
    CHARGE(56 + 28 + 28);
    if ((int16_t)stepped < (int16_t)pan_speed) {
      CHARGE(70);
    } else {
      swap_d0_d2(c);
      CHARGE(56 + 42 + 70);
    }
  }
  uint16_t stored = (uint16_t)c->d[0];
  object_slot_velocity_x_write(player, stored);
  m68k_flags_move16(c, stored);
  CHARGE(84 + 112);
  m68k_rts(c);
}
