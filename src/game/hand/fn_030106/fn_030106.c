#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HANDOVER_ROUTINE 0x010C

void hand_030106(struct cpu *c)
{
  SYNC(0x030106);

  uint32_t object = c->a[0];
  uint16_t link = linked_object_layout_linked_object_read(object);

  if (link == 0) {
    m68k_flags_logic16(c, link);
    CHARGE(84 + 56 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t linked = (uint32_t)(int32_t)(int16_t)link;
  object_slot_routine_write(linked, HANDOVER_ROUTINE);
  linked_object_layout_linked_object_write(object, 0);
  c->a[1] = linked;
  m68k_flags_move16(c, 0);

  CHARGE(84 + 70 + 84 + 84 + 112 + 112);
  m68k_rts(c);
}
