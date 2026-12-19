#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DIRECTION_NEGATIVE_FROM 2
#define DIRECTION_VERTICAL_BIT 0x01
#define DIRECTION_UP 3
#define LEVEL_FLAG_BIT_3 0x08
#define ANGLE_TARGET_AFTER_UP 0xC0

void hand_019A4C(struct cpu *c)
{
  SYNC(0x019A4C);

  uint32_t object = c->a[0];
  uint8_t direction = (uint8_t)c->d[0];
  uint16_t step = (uint16_t)c->d[3];
  CHARGE(56);
  if (direction < DIRECTION_NEGATIVE_FROM) {
    CHARGE(70);
  } else {
    step = (uint16_t)(0 - step);
    c->d[3] = (c->d[3] & 0xFFFF0000u) | step;
    CHARGE(56 + 28);
  }
  CHARGE(70);

  if (!(direction & DIRECTION_VERTICAL_BIT)) {
    uint16_t x = player_object_layout_x_read(object);
    uint16_t moved_x = (uint16_t)(x + step);
    player_object_layout_x_write(object, moved_x);
    m68k_flags_add16(c, step, x, moved_x);
    CHARGE(56 + 112 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t y = player_object_layout_y_read(object);
  uint16_t moved_y = (uint16_t)(y + step);
  player_object_layout_y_write(object, moved_y);
  m68k_flags_add16(c, step, y, moved_y);
  CHARGE(70 + 112);
  m68k_flags_cmp8(c, DIRECTION_UP, direction, (uint8_t)(direction - DIRECTION_UP));
  if (direction != DIRECTION_UP) {
    CHARGE(56 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t level_flag = player_object_layout_level_flag_read(object);
  player_object_layout_level_flag_write(object, level_flag & (uint8_t)~LEVEL_FLAG_BIT_3);
  c->z = (uint8_t)((level_flag & LEVEL_FLAG_BIT_3) == 0);
  if (!(level_flag & LEVEL_FLAG_BIT_3)) {
    CHARGE(56 + 56 + 140 + 70 + 112);
    m68k_rts(c);
    return;
  }

  object_angle_target_write(ANGLE_TARGET_AFTER_UP);
  m68k_flags_move8(c, ANGLE_TARGET_AFTER_UP);
  CHARGE(56 + 56 + 140 + 56 + 140 + 112);
  m68k_rts(c);
}
