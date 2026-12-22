#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_SUBSTATE 0x14

void hand_0254A8(struct cpu *c)
{
  SYNC(0x0254A8);

  uint32_t object = c->a[0];
  uint16_t delay = object_slot_delay_frames_read(object);
  uint16_t remaining = (uint16_t)(delay - 1);
  object_slot_delay_frames_write(object, remaining);
  if (remaining != 0) {
    m68k_flags_sub16(c, 1, delay, remaining);
    CHARGE(70 + 112 + 70 + 112);
  } else {
    /* X survives from the subq; the move.b sets the other flags. */
    c->x = 0;
    level_object_substate_write(object, NEXT_SUBSTATE);
    m68k_flags_move8(c, NEXT_SUBSTATE);
    CHARGE(70 + 112 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
