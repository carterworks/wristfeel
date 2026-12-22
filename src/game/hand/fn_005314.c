#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ANIMATION_ENDED_BIT 0x04

void hand_005314(struct cpu *c)
{
  SYNC(0x005314);

  uint32_t object = c->a[0];
  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, (uint8_t)(flags & ~ANIMATION_ENDED_BIT));
  object_slot_frame_index_write(object, 0);
  object_slot_frame_timer_write(object, 0);
  m68k_flags_move8(c, 0);

  CHARGE(140 + 112 + 112 + 112);
  m68k_rts(c);
}
