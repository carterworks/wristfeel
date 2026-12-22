#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PATROL_ROUTINE 0x430
#define PATROL_X_MIN 0x80
#define PATROL_X_MAX 0x180
#define START_FRAME 1
#define SIGNAL_PAIR_START 0x0101

void hand_041212(struct cpu *c)
{
  SYNC(0x041212);

  uint32_t object = c->a[0];
  object_slot_routine_write(object, PATROL_ROUTINE);
  uint16_t y = level_object_y_read(object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  patrol_object_y_min_write(object, y);
  patrol_object_y_max_write(object, y);
  patrol_object_x_min_write(object, PATROL_X_MIN);
  patrol_object_x_max_write(object, PATROL_X_MAX);
  object_slot_frame_write(object, START_FRAME);
  m68k_flags_move8(c, START_FRAME);
  CHARGE(84 + 84 + 84 + 84 + 112 + 112 + 112);

  SYNC(0x041234);

  object = c->a[0];
  c->d[0] = 0;
  level_object_touch_flags_write(object, 0);
  object_slot_state_write(object, 0);
  object_slot_flags_write(object, 0);
  object_slot_terrain_offset_write(object, 0);
  object_slot_signal_flags_write(object, SIGNAL_PAIR_START);
  m68k_flags_move16(c, SIGNAL_PAIR_START);
  CHARGE(28 + 84 + 84 + 84 + 84 + 112 + 112);
  m68k_rts(c);
}
