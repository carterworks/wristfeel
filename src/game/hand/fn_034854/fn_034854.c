#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PATROL_ROUTINE 0x4F4
#define START_FRAME 1

void hand_034854(struct cpu *c)
{
  SYNC(0x034854);

  uint32_t source = c->a[0];
  uint32_t object = c->a[1];
  object_slot_routine_write(object, PATROL_ROUTINE);
  level_object_x_write(object, level_object_x_read(source));
  level_object_y_write(object, level_object_y_read(source));
  wr32(object + patrol_object_y_min, rd32(source + patrol_object_y_min));
  wr32(object + patrol_object_x_max, rd32(source + patrol_object_x_max));
  object_slot_frame_write(object, START_FRAME);
  m68k_flags_move8(c, START_FRAME);
  CHARGE(84 + 140 + 140 + 196 + 196 + 112 + 112);
  m68k_rts(c);
}
