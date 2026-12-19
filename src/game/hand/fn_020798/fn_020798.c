#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TOWARD_X_MIN 2
#define TOWARD_X_MAX 4
#define RESULT_TOWARD_X_MIN 0x28
#define RESULT_TOWARD_X_MAX 0x08

static void finish(struct cpu *c, uint32_t object, uint16_t direction, uint32_t result)
{
  patrol_object_direction_write(object, direction);
  c->d[0] = result;
  m68k_flags_move32(c, result);
  CHARGE(112 + 28);
}

void hand_020798(struct cpu *c)
{
  SYNC(0x020798);

  uint32_t object = c->a[0];
  int16_t x = (int16_t)level_object_x_read(object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | (uint16_t)x;
  uint16_t direction = patrol_object_direction_read(object);
  m68k_flags_cmp16(c, TOWARD_X_MIN, direction, (uint16_t)(direction - TOWARD_X_MIN));
  CHARGE(70 + 84 + 112);
  if (direction == TOWARD_X_MIN) {
    CHARGE(56);
  } else {
    int16_t x_max = (int16_t)patrol_object_x_max_read(object);
    m68k_flags_cmp16(c, (uint16_t)x_max, (uint16_t)x, (uint16_t)(x - x_max));
    CHARGE(70 + 84);
    if (x <= x_max) {
      CHARGE(56);
      finish(c, object, TOWARD_X_MAX, RESULT_TOWARD_X_MAX);
      CHARGE(112);
      m68k_rts(c);
      return;
    }
    CHARGE(70);
  }

  for (;;) {
    SYNC(0x020810);
    int16_t x_min = (int16_t)patrol_object_x_min_read(object);
    m68k_flags_cmp16(c, (uint16_t)x_min, (uint16_t)x, (uint16_t)(x - x_min));
    CHARGE(84);
    if (x >= x_min) {
      CHARGE(56);
      finish(c, object, TOWARD_X_MIN, RESULT_TOWARD_X_MIN);
      CHARGE(70);
      break;
    }
    int16_t x_max = (int16_t)patrol_object_x_max_read(object);
    m68k_flags_cmp16(c, (uint16_t)x_max, (uint16_t)x, (uint16_t)(x - x_max));
    CHARGE(70 + 84);
    if (x <= x_max) {
      CHARGE(56);
      finish(c, object, TOWARD_X_MAX, RESULT_TOWARD_X_MAX);
      break;
    }
    CHARGE(70);
  }
  CHARGE(112);
  m68k_rts(c);
}
