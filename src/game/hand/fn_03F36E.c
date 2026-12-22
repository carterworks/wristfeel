#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define AREA_RIGHT 0x180
#define AREA_LEFT 0x80
#define AREA_BOTTOM 0x80
#define AREA_TOP 0x20
#define CLAMPED 1
#define INSIDE 0

static void compare_limit(struct cpu *c, uint16_t limit, uint16_t coordinate)
{
  c->d[0] = (c->d[0] & 0xFFFF0000u) | limit;
  m68k_flags_cmp16(c, coordinate, limit, (uint16_t)(limit - coordinate));
}

static void stop(struct cpu *c, uint32_t object)
{
  object_slot_velocity_x_write(object, 0);
  object_slot_velocity_y_write(object, 0);
  c->d[0] = CLAMPED;
  m68k_flags_move32(c, CLAMPED);
}

void hand_03F36E(struct cpu *c)
{
  SYNC(0x03F36E);
  uint32_t self = c->a[0];
  uint16_t x = rd16(object_03f0_x_fixed);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | x;
  compare_limit(c, AREA_RIGHT, x);
  CHARGE(84 + 56 + 28);
  uint16_t clamped_x = AREA_RIGHT;
  int out_of_area = (int16_t)AREA_RIGHT < (int16_t)x;
  if (out_of_area) {
    CHARGE(70);
  } else {
    compare_limit(c, AREA_LEFT, x);
    CHARGE(56 + 56 + 28);
    clamped_x = AREA_LEFT;
    out_of_area = (int16_t)AREA_LEFT > (int16_t)x;
    if (out_of_area) {
      CHARGE(70);
    } else {
      CHARGE(56);
    }
  }
  if (out_of_area) {
    wr16(object_03f0_x_fixed, clamped_x);
    level_object_x_write(self, clamped_x);
    stop(c, self);
    CHARGE(84 + 84 + 168 + 28 + 112);
    m68k_rts(c);
    return;
  }
  SYNC(0x03F382);

  self = c->a[0];
  uint16_t y = rd16(object_03f0_y_fixed);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | y;
  compare_limit(c, AREA_BOTTOM, y);
  CHARGE(84 + 56 + 28);
  uint16_t clamped_y = AREA_BOTTOM;
  out_of_area = (int16_t)AREA_BOTTOM < (int16_t)y;
  if (out_of_area) {
    CHARGE(70);
  } else {
    compare_limit(c, AREA_TOP, y);
    CHARGE(56 + 56 + 28);
    clamped_y = AREA_TOP;
    out_of_area = (int16_t)AREA_TOP > (int16_t)y;
    if (out_of_area) {
      CHARGE(70);
    } else {
      CHARGE(56);
    }
  }
  if (out_of_area) {
    wr16(object_03f0_y_fixed, clamped_y);
    level_object_y_write(self, clamped_y);
    stop(c, self);
    CHARGE(84 + 84 + 168 + 28 + 112);
    m68k_rts(c);
    return;
  }
  c->d[0] = INSIDE;
  m68k_flags_move32(c, INSIDE);
  CHARGE(28 + 112);
  m68k_rts(c);
}
