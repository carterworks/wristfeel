#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define CRUISE_SPEED 0x340
#define SPEED_UP_STEP 8
#define SLOW_DOWN_STEP 3

static uint16_t negate(struct cpu *c, uint16_t value)
{
  uint16_t negated = (uint16_t)(0u - value);
  m68k_flags_sub16(c, value, 0, negated);
  return negated;
}

void hand_01D578(struct cpu *c)
{
  SYNC(0x01D578);

  uint32_t player = c->a[0];
  c->d[5] = 0;
  uint16_t speed = player_object_layout_ground_speed_read(player);
  c->d[1] = speed;
  m68k_flags_move16(c, speed);
  if (speed == 0) {
    CHARGE(28 + 28 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(28 + 28 + 84 + 84);
  uint16_t magnitude = speed;
  if ((int16_t)speed < 0) {
    c->d[5] = 1;
    magnitude = negate(c, speed);
    c->d[1] = magnitude;
    CHARGE(84 + 28 + 28);
  } else {
    CHARGE(70);
  }
  m68k_flags_cmp16(c, CRUISE_SPEED, magnitude, (uint16_t)(magnitude - CRUISE_SPEED));
  if (magnitude == CRUISE_SPEED) {
    CHARGE(56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(56 + 56);

  SYNC(0x01D592);
  uint16_t settled;
  if ((int16_t)magnitude > CRUISE_SPEED) {
    settled = (uint16_t)(magnitude - SLOW_DOWN_STEP);
    m68k_flags_sub16(c, SLOW_DOWN_STEP, magnitude, settled);
    CHARGE(70 + 28 + 56);
    if ((int16_t)settled > CRUISE_SPEED) {
      CHARGE(70);
    } else {
      settled = CRUISE_SPEED;
      CHARGE(56 + 56);
    }
  } else {
    settled = (uint16_t)(magnitude + SPEED_UP_STEP);
    m68k_flags_add16(c, SPEED_UP_STEP, magnitude, settled);
    CHARGE(56 + 28 + 56);
    if ((int16_t)settled <= CRUISE_SPEED) {
      CHARGE(70);
    } else {
      settled = CRUISE_SPEED;
      CHARGE(56 + 56 + 70);
    }
  }
  CHARGE(28);
  if (c->d[5] != 0) {
    settled = negate(c, settled);
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[1] = settled;
  player_object_layout_ground_speed_write(player, settled);
  m68k_flags_move16(c, settled);
  CHARGE(84 + 112);
  m68k_rts(c);
}
