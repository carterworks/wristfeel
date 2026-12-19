#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PATROL_ROUTINE 0x4F4
#define START_FRAME 5
#define OFFSET_X 0x24
#define OFFSET_Y 4

void hand_048BDE(struct cpu *c)
{
  SYNC(0x048BDE);

  uint32_t parent = c->a[0];
  uint32_t object = (uint32_t)(int32_t)(int16_t)object_slot_next_read(parent);
  c->a[1] = object;
  object_slot_routine_write(object, PATROL_ROUTINE);
  object_slot_frame_write(object, START_FRAME);
  uint16_t parent_y = level_object_y_read(parent);
  uint16_t x = (uint16_t)(level_object_x_read(parent) + OFFSET_X);
  uint16_t y = (uint16_t)(parent_y + OFFSET_Y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | x;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | y;
  level_object_x_write(object, x);
  level_object_y_write(object, y);
  m68k_flags_move16(c, y);
  /* X keeps the carry of the addq.w: the moves after it leave X alone. */
  c->x = (uint8_t)(parent_y + OFFSET_Y > 0xFFFF);
  CHARGE(84 + 84 + 112 + 84 + 84 + 56 + 28 + 84 + 84);

  SYNC(0x048C02);

  parent = c->a[0];
  object = c->a[1];
  patrol_object_x_max_write(object, level_object_x_read(parent));
  patrol_object_x_min_write(object, level_object_x_read(parent));
  patrol_object_y_min_write(object, level_object_y_read(parent));
  uint16_t box_y = level_object_y_read(parent);
  patrol_object_y_max_write(object, box_y);
  m68k_flags_move16(c, box_y);
  CHARGE(140 + 140 + 140 + 140 + 112);
  m68k_rts(c);
}
